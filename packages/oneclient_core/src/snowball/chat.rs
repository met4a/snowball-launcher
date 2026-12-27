//! Snowball's global chat
//!
//! Minecraft hands every player a key pair signed by Mojang. The launcher signs the server's
//! one-time id with it, which proves the account without the Minecraft token ever leaving for
//! anyone but Mojang

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use chrono::{DateTime, Utc};
use futures_util::{SinkExt, TryStreamExt};
use oneclient_auth::MinecraftAccount;
use oneclient_common::constants::SNOWBALL_CHAT_URL;
use parking_lot::Mutex;
use reqwest::{Method, StatusCode};
use reqwest_websocket::{Message, Upgrade};
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::json;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use super::admin::{
    AdminAction, AdminDesk, BugReport, CapeRequest, GivenRank, Lookup, MAX_ANNOUNCEMENT_LENGTH,
    Person, RankHolder,
};
use super::moderation::{RateLimit, moderate};
use crate::state::LauncherState;

pub use super::moderation::MAX_MESSAGE_LENGTH;

const CERTIFICATES_URL: &str = "https://api.minecraftservices.com/player/certificates";
const HISTORY: usize = 200;
const FIRST_RETRY: Duration = Duration::from_secs(3);
const LAST_RETRY: Duration = Duration::from_secs(60);
const PING_EVERY: Duration = Duration::from_secs(30);

/// Handed out by the chat server, from least to most
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(from = "String")]
pub enum Rank {
    #[default]
    Snowball,
    Plus,
    Tester,
    BugHunter,
    Partner,
    Staff,
    Developer,
    Owner,
}

impl From<String> for Rank {
    fn from(id: String) -> Self {
        Self::ALL
            .into_iter()
            .find(|rank| rank.id() == id)
            .unwrap_or_default()
    }
}

impl Serialize for Rank {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.id())
    }
}

impl Rank {
    pub const ALL: [Self; 8] = [
        Self::Snowball,
        Self::Plus,
        Self::Tester,
        Self::BugHunter,
        Self::Partner,
        Self::Staff,
        Self::Developer,
        Self::Owner,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Snowball => "snowball",
            Self::Plus => "plus",
            Self::Tester => "tester",
            Self::BugHunter => "bug_hunter",
            Self::Partner => "partner",
            Self::Staff => "staff",
            Self::Developer => "developer",
            Self::Owner => "owner",
        }
    }

    /// Nothing for a plain player, who gets no tag
    pub fn label(self) -> Option<&'static str> {
        Some(match self {
            Self::Snowball => return None,
            Self::Plus => "Snowball+",
            Self::Tester => "Tester",
            Self::BugHunter => "Bug hunter",
            Self::Partner => "Partner",
            Self::Staff => "Staff",
            Self::Developer => "Developer",
            Self::Owner => "Owner",
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ChatMessage {
    pub id: String,
    pub name: String,
    pub uuid: String,
    pub text: String,
    pub at: String,
    pub staff: bool,
    pub rank: Rank,
    /// The id of a Snowball+ name colour
    pub colour: Option<String>,
    /// The launcher's own note, such as "you are muted"
    #[serde(skip)]
    pub system: bool,
}

impl ChatMessage {
    fn note(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            at: Utc::now().to_rfc3339(),
            system: true,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ChatStatus {
    #[default]
    Offline,
    Connecting,
    Online,
    /// Why chat is not available, in words the player can act on
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatSnapshot {
    pub status: ChatStatus,
    pub online: u64,
    pub announcement: Option<String>,
    pub rank: Rank,
    pub messages: Arc<Vec<ChatMessage>>,
    pub admin: AdminDesk,
}

pub struct ChatRoom {
    state: watch::Sender<ChatSnapshot>,
    outgoing: Mutex<Option<mpsc::UnboundedSender<String>>>,
    limit: Mutex<RateLimit>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

pub fn room() -> &'static ChatRoom {
    static ROOM: OnceLock<ChatRoom> = OnceLock::new();
    ROOM.get_or_init(|| ChatRoom {
        state: watch::Sender::new(ChatSnapshot::default()),
        outgoing: Mutex::new(None),
        limit: Mutex::new(RateLimit::default()),
        task: Mutex::new(None),
    })
}

/// A refusal that trying again will not change
enum Failure {
    Final(String),
    Retry(String),
}

impl Failure {
    fn retry(err: impl std::fmt::Display) -> Self {
        Self::Retry(err.to_string())
    }
}

impl ChatRoom {
    pub fn snapshot(&self) -> ChatSnapshot {
        self.state.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<ChatSnapshot> {
        self.state.subscribe()
    }

    /// Joins as the selected account and stays in until [`Self::leave`]. One connection at a time
    pub fn join(&'static self, state: Arc<LauncherState>) {
        let mut task = self.task.lock();
        if task.as_ref().is_some_and(|task| !task.is_finished()) {
            return;
        }
        *task = Some(tokio::spawn(self.stay_connected(state)));
    }

    pub fn leave(&self) {
        if let Some(task) = self.task.lock().take() {
            task.abort();
        }
        self.outgoing.lock().take();
        self.state.send_modify(|chat| {
            chat.status = ChatStatus::Offline;
            chat.online = 0;
        });
    }

    /// Leaves and joins again, for when another account was picked
    pub fn rejoin(&'static self, state: Arc<LauncherState>) {
        self.leave();
        self.state.send_modify(forget_account);
        self.join(state);
    }

    /// Sends a message after the checks the server will make again
    pub fn send(&self, text: &str) -> Result<(), String> {
        let text = moderate(text)?;
        if self.outgoing.lock().is_none() {
            return Err("You are not connected to chat.".into());
        }
        if let Some(wait) = self.limit.lock().check(Instant::now()) {
            return Err(format!(
                "Slow down a moment ({}s).",
                wait.as_secs_f32().ceil()
            ));
        }
        self.send_raw(json!({ "type": "msg", "text": text }))
    }

    /// Files a report under the signed-in account
    pub fn report_bug(&self, title: &str, detail: &str) -> Result<(), String> {
        let (title, detail) = (title.trim(), detail.trim());
        if title.is_empty() || detail.is_empty() {
            return Err("A title and a description are needed.".into());
        }
        self.send_raw(json!({
            "type": "bug",
            "title": title,
            "detail": detail,
            "snowball": env!("CARGO_PKG_VERSION"),
        }))
    }

    /// Asks the server for something only staff may do. The answer arrives in the snapshot
    pub fn admin(&self, action: &AdminAction) -> Result<(), String> {
        let mut payload = json!(action);
        payload["type"] = "admin".into();
        self.send_raw(payload)
    }

    /// Shows a text to everyone, or takes it down again without one
    pub fn announce(&self, text: Option<&str>) -> Result<(), String> {
        let text = text.map(str::trim);
        if text.is_some_and(str::is_empty) {
            return Err("Type an announcement first.".into());
        }
        if text.is_some_and(|text| text.encode_utf16().count() > MAX_ANNOUNCEMENT_LENGTH) {
            return Err(format!(
                "An announcement has at most {MAX_ANNOUNCEMENT_LENGTH} letters."
            ));
        }
        self.state.send_modify(|chat| chat.admin.announcing = true);
        self.send_raw(json!({ "type": "announce", "text": text }))
    }

    fn send_raw(&self, payload: serde_json::Value) -> Result<(), String> {
        self.outgoing
            .lock()
            .as_ref()
            .and_then(|out| out.send(payload.to_string()).ok())
            .ok_or_else(|| "You are not connected to chat.".into())
    }

    fn set_status(&self, status: ChatStatus) {
        self.state.send_modify(|chat| chat.status = status);
    }

    async fn stay_connected(&'static self, state: Arc<LauncherState>) {
        let mut delay = FIRST_RETRY;
        loop {
            self.set_status(ChatStatus::Connecting);
            let mut connected = false;
            let ended = self.run(&state, &mut connected).await;
            self.outgoing.lock().take();
            if connected {
                delay = FIRST_RETRY;
            }

            match ended {
                Ok(()) => self.set_status(ChatStatus::Offline),
                Err(Failure::Retry(reason)) => {
                    tracing::info!("chat connection ended: {reason}");
                    self.set_status(if connected {
                        ChatStatus::Connecting
                    } else {
                        ChatStatus::Failed(reason)
                    });
                }
                Err(Failure::Final(reason)) => {
                    tracing::info!("cannot join chat: {reason}");
                    self.state.send_modify(forget_account);
                    self.set_status(ChatStatus::Failed(reason));
                    return;
                }
            }

            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(LAST_RETRY);
        }
    }

    async fn run(&self, state: &LauncherState, connected: &mut bool) -> Result<(), Failure> {
        if oneclient_common::consent::blocks_url(SNOWBALL_CHAT_URL) {
            return Err(Failure::Final(
                "Chat is off because the terms were declined. You can accept them in Settings."
                    .into(),
            ));
        }
        let account = state
            .auth
            .default_account_for_launch()
            .await
            .map_err(Failure::retry)?
            .filter(MinecraftAccount::is_microsoft)
            .ok_or_else(|| {
                Failure::Final(
                    "Global chat needs a Microsoft account, so that names cannot be faked.".into(),
                )
            })?;

        let ticket = prove_identity(state, &account).await?;
        let url = reqwest::Url::parse_with_params(
            &format!("{SNOWBALL_CHAT_URL}/ws"),
            [("ticket", ticket)],
        )
        .map_err(Failure::retry)?;
        let mut socket = socket_client()
            .map_err(Failure::retry)?
            .get(url)
            .upgrade()
            .send()
            .await
            .map_err(Failure::retry)?
            .into_websocket()
            .await
            .map_err(Failure::retry)?;

        let (sender, mut outgoing) = mpsc::unbounded_channel();
        *self.outgoing.lock() = Some(sender);
        *connected = true;
        self.state.send_modify(|chat| {
            chat.status = ChatStatus::Online;
            chat.online = chat.online.max(1);
            chat.admin.account = Some(account.id);
        });

        let mut ping = tokio::time::interval(PING_EVERY);
        ping.tick().await;
        loop {
            tokio::select! {
                _ = ping.tick() => {
                    if account_changed(state, account.id).await {
                        self.state.send_modify(forget_account);
                        return Ok(());
                    }
                    socket.send(Message::Ping(bytes::Bytes::new())).await.map_err(Failure::retry)?;
                }
                Some(text) = outgoing.recv() => {
                    socket.send(Message::Text(text)).await.map_err(Failure::retry)?;
                }
                message = socket.try_next() => match message.map_err(Failure::retry)? {
                    Some(Message::Text(text)) => self.receive(&text),
                    Some(Message::Close { .. }) | None => {
                        return Err(Failure::Retry("the server closed the connection".into()));
                    }
                    Some(_) => {}
                }
            }
        }
    }

    fn receive(&self, text: &str) {
        match serde_json::from_str::<Incoming>(text) {
            Ok(incoming) => {
                let stale = outdated_lists(&incoming);
                self.state
                    .send_modify(|chat| apply_incoming(chat, incoming));
                let desk = self.snapshot().admin;
                for list in stale {
                    let on_screen = match list {
                        AdminAction::People => desk.people.is_some(),
                        AdminAction::Ranked => desk.ranked.is_some(),
                        _ => false,
                    };
                    if on_screen {
                        let _ = self.admin(list);
                    }
                }
            }
            Err(err) => tracing::debug!("chat sent something unreadable: {err}"),
        }
    }
}

fn forget_account(chat: &mut ChatSnapshot) {
    chat.rank = Rank::default();
    chat.admin = AdminDesk::default();
}

/// The lists an answer makes out of date
fn outdated_lists(incoming: &Incoming) -> &'static [AdminAction] {
    match incoming {
        Incoming::AdminResult {
            ok: true, action, ..
        } => match action.as_str() {
            "rank-set" => &[AdminAction::People, AdminAction::Ranked],
            "mute" | "unmute" => &[AdminAction::People],
            _ => &[],
        },
        _ => &[],
    }
}

async fn account_changed(state: &LauncherState, id: Uuid) -> bool {
    !matches!(state.auth.default_account().await, Ok(Some(account)) if account.id == id)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Incoming {
    Msg(ChatMessage),
    History {
        /// Missing when the reply is an account's rank history
        #[serde(default)]
        messages: Option<Vec<ChatMessage>>,
    },
    You {
        #[serde(default)]
        rank: Rank,
        #[serde(default)]
        permissions: Vec<String>,
        #[serde(default)]
        flags: BTreeMap<String, bool>,
    },
    Flags {
        #[serde(default)]
        flags: BTreeMap<String, bool>,
    },
    People {
        #[serde(default)]
        people: Vec<Person>,
    },
    Ranked {
        #[serde(default)]
        people: Vec<RankHolder>,
    },
    Bugs {
        #[serde(default)]
        bugs: Vec<BugReport>,
    },
    Capes {
        #[serde(default)]
        capes: Vec<CapeRequest>,
    },
    Lookup(Lookup),
    RankSet {
        uuid: String,
        #[serde(default)]
        rank: Rank,
        #[serde(default)]
        history: Vec<GivenRank>,
    },
    AdminResult {
        #[serde(default)]
        action: String,
        #[serde(default)]
        ok: bool,
        #[serde(default)]
        message: String,
    },
    Presence {
        #[serde(default)]
        online: u64,
    },
    Announce {
        #[serde(default)]
        text: Option<String>,
    },
    Error {
        #[serde(default)]
        message: String,
    },
    BugFiled {},
    #[serde(other)]
    Other,
}

fn apply_incoming(chat: &mut ChatSnapshot, incoming: Incoming) {
    let mut push = |message: ChatMessage| {
        let messages = Arc::make_mut(&mut chat.messages);
        messages.push(message);
        let extra = messages.len().saturating_sub(HISTORY);
        messages.drain(..extra);
    };
    match incoming {
        Incoming::Msg(message) => push(message),
        Incoming::Error { message } => push(ChatMessage::note(message)),
        Incoming::BugFiled {} => push(ChatMessage::note("Your report was sent. Thank you.")),
        Incoming::History {
            messages: Some(messages),
        } => chat.messages = Arc::new(messages),
        Incoming::History { messages: None } | Incoming::Other => {}
        Incoming::You {
            rank,
            permissions,
            flags,
        } => {
            chat.rank = rank;
            chat.admin.permissions = permissions;
            chat.admin.flags = flags;
        }
        Incoming::Flags { flags } => chat.admin.flags = flags,
        Incoming::People { people } => chat.admin.people = Some(Arc::new(people)),
        Incoming::Ranked { people } => chat.admin.ranked = Some(Arc::new(people)),
        Incoming::Bugs { bugs } => chat.admin.bugs = Some(Arc::new(bugs)),
        Incoming::Capes { capes } => chat.admin.capes = Some(Arc::new(capes)),
        Incoming::Lookup(lookup) => {
            chat.admin.lookup = Some(Arc::new(lookup));
            chat.admin.answered(true, "");
        }
        Incoming::RankSet {
            uuid,
            rank,
            history,
        } => chat.admin.rank_changed(&uuid, rank, history),
        Incoming::AdminResult { ok, message, .. } => chat.admin.answered(ok, message),
        Incoming::Presence { online } => chat.online = online,
        Incoming::Announce { text } => {
            chat.announcement = text.filter(|text| !text.trim().is_empty());
            if std::mem::take(&mut chat.admin.announcing) {
                chat.admin.answered(
                    true,
                    if chat.announcement.is_some() {
                        "Everyone sees your announcement now."
                    } else {
                        "The announcement is down."
                    },
                );
            }
        }
    }
}

fn socket_client() -> Result<reqwest::Client, reqwest::Error> {
    oneclient_net::install_crypto_provider();
    reqwest::Client::builder()
        .tcp_keepalive(Some(Duration::from_secs(15)))
        .connect_timeout(Duration::from_secs(10))
        .http1_only()
        .tls_backend_rustls()
        .no_hickory_dns()
        .user_agent(concat!("SnowballClient ", env!("CARGO_PKG_VERSION")))
        .build()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Certificate {
    key_pair: KeyPair,
    public_key_signature_v2: String,
    expires_at: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyPair {
    private_key: String,
    public_key: String,
}

/// The ticket that opens the socket
async fn prove_identity(
    state: &LauncherState,
    account: &MinecraftAccount,
) -> Result<String, Failure> {
    #[derive(Deserialize)]
    struct Nonce {
        nonce: String,
    }
    #[derive(Deserialize)]
    struct Ticket {
        ticket: String,
    }
    #[derive(Default, Deserialize)]
    struct Refusal {
        error: Option<String>,
    }

    let net = &state.services.requester;
    let parse = |url: String| url.parse::<reqwest::Url>().map_err(Failure::retry);

    let Nonce { nonce } = net
        .send_json(
            Method::GET,
            parse(format!("{SNOWBALL_CHAT_URL}/nonce"))?,
            None,
            &[],
        )
        .await
        .map_err(Failure::retry)?;
    if !(16..=64).contains(&nonce.len()) || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::Retry(
            "The chat server sent something unexpected.".into(),
        ));
    }

    let request = net
        .http()
        .post(CERTIFICATES_URL)
        .bearer_auth(&account.access_token)
        .build()
        .map_err(Failure::retry)?;
    let response = net.send(request).await.map_err(Failure::retry)?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(refused_by_minecraft(status, &body));
    }
    let certificate: Certificate = serde_json::from_str(&body)
        .map_err(|_| Failure::Retry("Minecraft did not return a usable chat key.".into()))?;

    let signature = sign(&certificate.key_pair.private_key, nonce.as_bytes())
        .ok_or_else(|| Failure::Retry("Minecraft did not return a usable chat key.".into()))?;
    let request = net
        .http()
        .post(format!("{SNOWBALL_CHAT_URL}/auth"))
        .json(&json!({
            "name": account.username,
            "uuid": account.id.simple().to_string(),
            "nonce": nonce,
            "publicKey": certificate.key_pair.public_key,
            "keySignature": certificate.public_key_signature_v2,
            "expiresAt": certificate.expires_at.timestamp_millis(),
            "signature": signature,
        }))
        .build()
        .map_err(Failure::retry)?;
    let response = net.send(request).await.map_err(Failure::retry)?;
    let status = response.status();
    if !status.is_success() {
        let refusal: Refusal = response.json().await.unwrap_or_default();
        let reason = refusal.error.unwrap_or_else(|| status.to_string());
        return Err(Failure::Retry(format!(
            "Snowball could not confirm the account: {reason}."
        )));
    }
    let Ticket { ticket } = response.json().await.map_err(Failure::retry)?;
    Ok(ticket)
}

fn refused_by_minecraft(status: StatusCode, body: &str) -> Failure {
    let body = body.to_lowercase();
    if body.contains("insufficientprivileges") || body.contains("multiplayer") {
        return Failure::Final("This Microsoft account is not allowed to play multiplayer, so Minecraft will not vouch for it. Turn multiplayer on in the account's Xbox privacy settings and try again.".into());
    }
    if body.contains("userbanned") {
        return Failure::Final(
            "This account is banned from Minecraft multiplayer, so it cannot join Snowball chat."
                .into(),
        );
    }
    if status == StatusCode::UNAUTHORIZED {
        return Failure::Final(
            "Minecraft did not accept the sign-in. Sign in to the account again.".into(),
        );
    }
    Failure::Retry(format!(
        "Minecraft would not vouch for this account ({}).",
        status.as_u16()
    ))
}

/// Mojang labels the key "RSA PRIVATE KEY" although what is inside is PKCS#8
fn sign(private_key: &str, message: &[u8]) -> Option<String> {
    let encoded: String = private_key
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .map(str::trim)
        .collect();
    let der = BASE64_STANDARD.decode(encoded).ok()?;
    let key = RsaKeyPair::from_pkcs8(&der)
        .or_else(|_| RsaKeyPair::from_der(&der))
        .ok()?;
    let mut signature = vec![0; key.public().modulus_len()];
    key.sign(
        &RSA_PKCS1_SHA256,
        &ring::rand::SystemRandom::new(),
        message,
        &mut signature,
    )
    .ok()?;
    Some(BASE64_STANDARD.encode(signature))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(chat: &mut ChatSnapshot, text: &str) {
        apply_incoming(chat, serde_json::from_str(text).unwrap());
    }

    #[test]
    fn follows_what_the_server_sends_after_joining() {
        let mut chat = ChatSnapshot::default();
        apply(
            &mut chat,
            r#"{"type":"you","rank":"bug_hunter","permissions":["x"],"owner":false,"flags":{}}"#,
        );
        apply(
            &mut chat,
            r#"{"type":"history","messages":[{"id":"1","name":"A","uuid":"u","text":"hi","at":"2026-01-01T00:00:00Z","staff":false,"rank":"owner"}]}"#,
        );
        apply(&mut chat, r#"{"type":"announce","text":null}"#);
        apply(&mut chat, r#"{"type":"presence","online":4}"#);
        assert_eq!(chat.rank, Rank::BugHunter);
        assert_eq!(chat.messages[0].rank, Rank::Owner);
        assert_eq!(chat.online, 4);
        assert_eq!(chat.announcement, None);
    }

    #[test]
    fn unknown_messages_and_ranks_change_nothing() {
        let mut chat = ChatSnapshot::default();
        apply(&mut chat, r#"{"type":"confetti","amount":3}"#);
        apply(&mut chat, r#"{"type":"history","uuid":"u","history":[]}"#);
        apply(&mut chat, r#"{"type":"you","rank":"emperor"}"#);
        assert_eq!(chat, ChatSnapshot::default());
    }

    #[test]
    fn staff_get_their_lists_and_an_answer_to_every_action() {
        let mut chat = ChatSnapshot::default();
        apply(
            &mut chat,
            r#"{"type":"you","rank":"owner","permissions":["base","everything"],"owner":true,"flags":{"chat":true,"beta":false}}"#,
        );
        assert!(chat.admin.has_tools());
        assert_eq!(chat.admin.flags.get("beta"), Some(&false));
        assert_eq!(chat.admin.people, None);

        apply(
            &mut chat,
            r#"{"type":"people","people":[{"uuid":"a","name":"Ann","rank":"plus","last":1766800000000,"muted":true,"first":1}],"stats":{}}"#,
        );
        assert!(chat.admin.people.as_ref().unwrap()[0].muted);
        apply(
            &mut chat,
            r#"{"type":"bugs","bugs":[{"id":"1","title":"T","detail":"D","status":"investigating","at":"2026-01-01T00:00:00Z","logs":""}]}"#,
        );
        assert_eq!(
            chat.admin.bugs.as_ref().unwrap()[0].status,
            super::super::admin::BugStatus::Investigating
        );

        apply(
            &mut chat,
            r#"{"type":"lookup","found":true,"name":"Ann","uuid":"a","rank":"plus","given":null,"history":[],"seen":null}"#,
        );
        // A lookup is its own answer, the server sends no admin-result with it
        assert_eq!(chat.admin.answer.number, 1);
        apply(
            &mut chat,
            r#"{"type":"rank-set","uuid":"a","rank":"staff","history":[{"rank":"staff","byName":"Me","at":5}]}"#,
        );
        let lookup = chat.admin.lookup.clone().unwrap();
        assert_eq!(lookup.rank, Rank::Staff);
        assert_eq!(lookup.given.as_ref().unwrap().by_name, "Me");

        let refused = r#"{"type":"admin-result","action":"mute","ok":false,"message":"No."}"#;
        apply(&mut chat, refused);
        apply(&mut chat, refused);
        assert_eq!(chat.admin.answer.number, 3);
        assert!(!chat.admin.answer.ok);

        forget_account(&mut chat);
        assert_eq!(chat.admin, AdminDesk::default());
    }

    #[test]
    fn a_rank_or_a_mute_brings_the_lists_up_to_date() {
        let stale = |text: &str| outdated_lists(&serde_json::from_str(text).unwrap()).len();
        assert_eq!(
            stale(r#"{"type":"admin-result","action":"rank-set","ok":true}"#),
            2
        );
        assert_eq!(
            stale(r#"{"type":"admin-result","action":"mute","ok":true}"#),
            1
        );
        assert_eq!(
            stale(r#"{"type":"admin-result","action":"mute","ok":false}"#),
            0
        );
    }

    #[test]
    fn only_the_own_announcement_gets_an_answer() {
        let mut chat = ChatSnapshot::default();
        apply(&mut chat, r#"{"type":"announce","text":"Hello"}"#);
        assert_eq!(chat.admin.answer.number, 0);
        chat.admin.announcing = true;
        apply(&mut chat, r#"{"type":"announce","text":null}"#);
        assert_eq!(chat.admin.answer.number, 1);
        assert_eq!(chat.announcement, None);
    }

    #[test]
    fn a_refused_message_shows_as_a_note() {
        let mut chat = ChatSnapshot::default();
        apply(
            &mut chat,
            r#"{"type":"error","message":"Slow down a moment."}"#,
        );
        assert!(chat.messages[0].system);
    }

    #[test]
    fn keeps_only_the_newest_messages() {
        let mut chat = ChatSnapshot::default();
        for i in 0..HISTORY + 5 {
            apply(&mut chat, &format!(r#"{{"type":"msg","id":"{i}"}}"#));
        }
        assert_eq!(chat.messages.len(), HISTORY);
        assert_eq!(chat.messages[0].id, "5");
    }

    #[test]
    fn an_unusable_key_is_reported_instead_of_crashing() {
        assert_eq!(sign("not a key", b"x"), None);
        assert_eq!(sign("-----BEGIN RSA PRIVATE KEY-----\nAAAA\n", b"x"), None);
    }

    /// Real talk with the chat server up to the point an account is needed
    #[tokio::test]
    #[ignore = "uses the network"]
    async fn the_server_hands_out_a_one_time_id() {
        oneclient_net::install_crypto_provider();
        let body = reqwest::get(format!("{SNOWBALL_CHAT_URL}/nonce"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(body.contains("nonce"), "{body}");
    }
}
