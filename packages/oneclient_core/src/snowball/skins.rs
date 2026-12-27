//! The player's skins, in the folder the launcher and the Snowball mod share
//!
//! `skins.json` lists them and every picture is `<id>.png` beside it. Each change reads the list
//! again and touches only what it means to, so the launcher and the game never undo each other

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use oneclient_mc::{McError, MojangFullPlayerProfile, MojangSkin, SkinVariant};
use rand::RngExt;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::state::LauncherState;

/// Anything larger is refused before it is decoded
pub const MAX_SKIN_BYTES: usize = 64 * 1024;
pub const SKIN_NAME_MAX: usize = 32;
const LIST_FILE: &str = "skins.json";
/// The game writes a picture just before listing it. A picture this new that is named like an id
/// is left alone for a moment, or the same skin would be listed twice
const SETTLING: Duration = Duration::from_secs(10);
const TEXTURE_HOST: &str = "textures.minecraft.net";
const REQUEST_LIMIT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkinError {
    #[error("That isn't a Minecraft skin. Skins are PNG pictures of 64x64 or 64x32 pixels.")]
    NotASkin,
    #[error("That file is too big to be a skin. Skins are at most 64 KB.")]
    TooBig,
    #[error("That skin is no longer in your library.")]
    Gone,
    #[error("Sign in with a Microsoft account to change your skin.")]
    SignIn,
    #[error("Your Minecraft login has expired. Sign in again, then try once more.")]
    Expired,
    #[error("This Microsoft account doesn't own Minecraft: Java Edition.")]
    NoProfile,
    #[error("Mojang is limiting skin changes right now. Try again in a minute.")]
    Limited,
    #[error("Mojang refused this skin.")]
    Refused,
    #[error("Mojang refused this skin: {0}")]
    RefusedBecause(String),
    #[error("Couldn't reach Mojang. Check your connection and try again.")]
    Unreachable,
    #[error("Minecraft names are 3 to 16 letters, numbers or underscores.")]
    BadName,
    #[error("Mojang has no player called {0}.")]
    NoPlayer(String),
    #[error("{0} wears one of Minecraft's default skins, so there is nothing to add.")]
    DefaultSkin(String),
    #[error("Paste the whole link, starting with https://.")]
    BadLink,
    #[error("That link didn't give a skin. Check that it opens the picture itself.")]
    LinkFailed,
    #[error("The skins folder couldn't be used: {0}")]
    Folder(String),
}

pub type SkinResult<T> = Result<T, SkinError>;

fn folder(err: impl std::fmt::Display) -> SkinError {
    SkinError::Folder(err.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skin {
    pub id: String,
    pub name: String,
    pub variant: SkinVariant,
    pub favourite: bool,
    /// Milliseconds since 1970
    pub added: u64,
    pub source: String,
    /// What Mojang calls this picture, once it has been worn. Tells which skin is equipped
    pub texture: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkinChange {
    pub name: Option<String>,
    pub variant: Option<SkinVariant>,
    pub favourite: Option<bool>,
}

fn is_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_texture(hash: &str) -> bool {
    (1..=128).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// No control characters, 1 to 32 UTF-16 units, which is how the game counts them
fn clean_name(raw: &str) -> String {
    let mut name = String::new();
    let mut units = 0;
    for c in raw.trim().chars().filter(|c| !c.is_control()) {
        units += c.len_utf16();
        if units > SKIN_NAME_MAX {
            break;
        }
        name.push(c);
    }
    let name = name.trim();
    if name.is_empty() { "Skin" } else { name }.to_string()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The height from the PNG header, or None when it can't be a skin
fn skin_height(png: &[u8]) -> Option<u32> {
    if png.len() < 24 || png.len() > MAX_SKIN_BYTES {
        return None;
    }
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || &png[12..16] != b"IHDR" {
        return None;
    }
    let read = |at: usize| u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]);
    let (width, height) = (read(16), read(20));
    (width == 64 && matches!(height, 32 | 64)).then_some(height)
}

fn checked(png: &[u8]) -> SkinResult<()> {
    if png.len() > MAX_SKIN_BYTES {
        return Err(SkinError::TooBig);
    }
    skin_height(png).map(|_| ()).ok_or(SkinError::NotASkin)
}

/// A slim skin leaves the columns a fourth arm pixel would use empty
pub fn detect_variant(png: &[u8]) -> SkinVariant {
    if skin_height(png) != Some(64) {
        return SkinVariant::Classic;
    }
    let Ok(image) = image::load_from_memory_with_format(png, image::ImageFormat::Png) else {
        return SkinVariant::Classic;
    };
    let image = image.to_rgba8();
    if image.dimensions() != (64, 64) {
        return SkinVariant::Classic;
    }
    let clear = |xs: std::ops::RangeInclusive<u32>, ys: std::ops::RangeInclusive<u32>| {
        ys.into_iter()
            .all(|y| xs.clone().all(|x| image.get_pixel(x, y).0[3] == 0))
    };
    if clear(50..=51, 16..=19) && clear(54..=55, 20..=31) {
        SkinVariant::Slim
    } else {
        SkinVariant::Classic
    }
}

fn variant_id(variant: &SkinVariant) -> &'static str {
    match variant {
        SkinVariant::Classic => "classic",
        SkinVariant::Slim => "slim",
    }
}

fn parse(raw: &Value) -> Option<Skin> {
    let text = |key: &str| raw.get(key).and_then(Value::as_str);
    let id = text("id").filter(|id| is_id(id))?;
    let name = text("name").filter(|name| {
        !name.is_empty()
            && name.encode_utf16().count() <= SKIN_NAME_MAX
            && !name.chars().any(char::is_control)
    })?;
    let variant = match text("variant")? {
        "classic" => SkinVariant::Classic,
        "slim" => SkinVariant::Slim,
        _ => return None,
    };
    Some(Skin {
        id: id.to_string(),
        name: name.to_string(),
        variant,
        favourite: raw.get("favourite").and_then(Value::as_bool) == Some(true),
        added: raw
            .get("added")
            .and_then(Value::as_f64)
            .map_or(0, |ms| ms.max(0.) as u64),
        source: text("source").unwrap_or("file").to_string(),
        texture: text("texture")
            .filter(|hash| is_texture(hash))
            .map(str::to_string),
    })
}

fn listed(skin: &Skin) -> Value {
    let mut raw = json!({
        "id": skin.id,
        "name": skin.name,
        "variant": variant_id(&skin.variant),
        "favourite": skin.favourite,
        "added": skin.added,
        "source": skin.source,
    });
    if let Some(texture) = &skin.texture {
        raw["texture"] = json!(texture);
    }
    raw
}

/// The skin folder. One change runs at a time, so two clicks never undo each other
#[derive(Debug)]
pub struct SkinLibrary {
    dir: PathBuf,
    turn: tokio::sync::Mutex<()>,
}

struct List {
    document: Map<String, Value>,
    skins: Vec<Value>,
    damaged: bool,
}

impl SkinLibrary {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            turn: tokio::sync::Mutex::new(()),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn picture_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.png"))
    }

    async fn read(&self) -> List {
        let mut damaged = false;
        let document = match polyio::read(self.dir.join(LIST_FILE)).await {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(Value::Object(document))
                    if document.get("skins").is_some_and(Value::is_array) =>
                {
                    document
                }
                _ => {
                    damaged = true;
                    Map::new()
                }
            },
            Err(_) => Map::new(),
        };
        let mut document = document;
        let skins = match document.remove("skins") {
            Some(Value::Array(skins)) => skins,
            _ => Vec::new(),
        };
        List {
            document,
            skins,
            damaged,
        }
    }

    async fn write(&self, list: List) -> SkinResult<()> {
        let path = self.dir.join(LIST_FILE);
        if list.damaged {
            tracing::warn!("skins.json was damaged, keeping it as skins.json.damaged");
            let _ = polyio::copy(&path, self.dir.join("skins.json.damaged")).await;
        }
        let mut document = list.document;
        document
            .entry("schemaVersion")
            .or_insert_with(|| Value::from(1));
        document.insert("skins".into(), Value::Array(list.skins));
        polyio::write_json_atomic(&path, document)
            .await
            .map_err(folder)
    }

    fn new_id(&self, taken: &HashSet<String>) -> String {
        loop {
            let bytes: [u8; 6] = rand::rng().random();
            let id = bytes
                .iter()
                .fold(String::new(), |id, b| id + &format!("{b:02x}"));
            if !taken.contains(&id) && !self.picture_path(&id).exists() {
                return id;
            }
        }
    }

    /// Favourites first, then newest. Pictures dropped into the folder are listed first
    pub async fn list(&self) -> SkinResult<Vec<Skin>> {
        let _turn = self.turn.lock().await;
        polyio::create_dir_all(&self.dir).await.map_err(folder)?;

        let mut list = self.read().await;
        let taken: HashSet<String> = list
            .skins
            .iter()
            .filter_map(parse)
            .map(|skin| skin.id)
            .collect();
        let adopted = self.adopt(taken).await?;
        if !adopted.is_empty() {
            list.skins.extend(adopted.iter().map(listed));
            let skins = list.skins.clone();
            self.write(list).await?;
            list = List {
                document: Map::new(),
                skins,
                damaged: false,
            };
        }

        let mut skins: Vec<Skin> = list
            .skins
            .iter()
            .filter_map(parse)
            .filter(|skin| self.picture_path(&skin.id).is_file())
            .collect();
        skins.sort_by(|a, b| {
            b.favourite
                .cmp(&a.favourite)
                .then(b.added.cmp(&a.added))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(skins)
    }

    async fn adopt(&self, mut taken: HashSet<String>) -> SkinResult<Vec<Skin>> {
        let mut adopted = Vec::new();
        let mut entries = tokio::fs::read_dir(&self.dir).await.map_err(folder)?;
        while let Some(entry) = entries.next_entry().await.map_err(folder)? {
            let path = entry.path();
            let is_png = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"));
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if !is_png || taken.contains(stem) {
                continue;
            }
            let Ok(info) = entry.metadata().await else {
                continue;
            };
            let age = info.modified().ok().and_then(|at| at.elapsed().ok());
            if !info.is_file()
                || info.len() > MAX_SKIN_BYTES as u64
                || (is_id(stem) && age.is_none_or(|age| age < SETTLING))
            {
                continue;
            }
            let Ok(png) = polyio::read(&path).await else {
                continue;
            };
            if skin_height(&png).is_none() {
                continue;
            }
            let id = self.new_id(&taken);
            let name = clean_name(stem);
            // The game may have taken it a moment earlier. It is listed there and read next time
            if let Err(err) = polyio::rename(&path, self.picture_path(&id)).await {
                tracing::warn!("could not add a skin dropped into the folder: {err}");
                continue;
            }
            taken.insert(id.clone());
            adopted.push(Skin {
                id,
                name,
                variant: detect_variant(&png),
                favourite: false,
                added: now_ms(),
                source: "folder".into(),
                texture: None,
            });
        }
        Ok(adopted)
    }

    /// The picture is written before the list, so a skin is never listed without one
    pub async fn add(
        &self,
        png: &[u8],
        name: &str,
        source: &str,
        variant: Option<SkinVariant>,
        texture: Option<String>,
    ) -> SkinResult<Skin> {
        checked(png)?;
        let _turn = self.turn.lock().await;
        polyio::create_dir_all(&self.dir).await.map_err(folder)?;
        let mut list = self.read().await;
        let taken = list
            .skins
            .iter()
            .filter_map(parse)
            .map(|skin| skin.id)
            .collect();
        let skin = Skin {
            id: self.new_id(&taken),
            name: clean_name(name),
            variant: variant.unwrap_or_else(|| detect_variant(png)),
            favourite: false,
            added: now_ms(),
            source: source.into(),
            texture: texture.filter(|hash| is_texture(hash)),
        };
        polyio::write_atomic(self.picture_path(&skin.id), png)
            .await
            .map_err(folder)?;
        list.skins.push(listed(&skin));
        self.write(list).await?;
        Ok(skin)
    }

    async fn edit(&self, id: &str, edit: impl FnOnce(&mut Map<String, Value>)) -> SkinResult<Skin> {
        let _turn = self.turn.lock().await;
        if !self.picture_path(id).is_file() {
            return Err(SkinError::Gone);
        }
        let mut list = self.read().await;
        let raw = list
            .skins
            .iter_mut()
            .find(|raw| parse(raw).is_some_and(|skin| skin.id == id))
            .ok_or(SkinError::Gone)?;
        if let Value::Object(fields) = raw {
            edit(fields);
        }
        let skin = parse(raw).ok_or(SkinError::Gone)?;
        self.write(list).await?;
        Ok(skin)
    }

    pub async fn change(&self, id: &str, change: SkinChange) -> SkinResult<Skin> {
        self.edit(id, |fields| {
            if let Some(name) = change.name {
                fields.insert("name".into(), json!(clean_name(&name)));
            }
            if let Some(variant) = change.variant {
                fields.insert("variant".into(), json!(variant_id(&variant)));
            }
            if let Some(favourite) = change.favourite {
                fields.insert("favourite".into(), json!(favourite));
            }
        })
        .await
    }

    async fn worn_as(&self, id: &str, texture: &str) -> SkinResult<Skin> {
        self.edit(id, |fields| {
            fields.insert("texture".into(), json!(texture));
        })
        .await
    }

    /// The picture goes first. A picture without a listing would be taken for a dropped file
    pub async fn remove(&self, id: &str) -> SkinResult<()> {
        if !is_id(id) {
            return Err(SkinError::Gone);
        }
        let _turn = self.turn.lock().await;
        let path = self.picture_path(id);
        if path.is_file() {
            polyio::remove_file(&path).await.map_err(folder)?;
        }
        let mut list = self.read().await;
        list.skins
            .retain(|raw| raw.get("id").and_then(Value::as_str) != Some(id));
        self.write(list).await
    }

    pub async fn picture(&self, id: &str) -> SkinResult<Vec<u8>> {
        if !is_id(id) {
            return Err(SkinError::Gone);
        }
        polyio::read(self.picture_path(id))
            .await
            .map_err(|_| SkinError::Gone)
    }
}

pub fn library() -> SkinResult<&'static SkinLibrary> {
    static LIBRARY: LazyLock<Result<SkinLibrary, String>> = LazyLock::new(|| {
        oneclient_common::paths::skins_dir()
            .map(SkinLibrary::new)
            .map_err(|err| err.to_string())
    });
    LIBRARY
        .as_ref()
        .map_err(|err| SkinError::Folder(err.clone()))
}

/// Copies the skins kept by the previous Snowball launcher, once, when this folder is still new.
/// Nothing over there is changed
pub async fn bring_over(library: &SkinLibrary) {
    let Some(old) = oneclient_common::paths::previous_launcher_dir() else {
        return;
    };
    if let Err(err) = copy_library(&old.join("skins"), library).await {
        tracing::warn!("could not bring the old skins over: {err}");
    }
}

async fn copy_library(from: &Path, library: &SkinLibrary) -> SkinResult<()> {
    let _turn = library.turn.lock().await;
    let list = from.join(LIST_FILE);
    if library.dir.join(LIST_FILE).exists() || !list.is_file() {
        return Ok(());
    }
    polyio::create_dir_all(&library.dir).await.map_err(folder)?;
    let mut entries = tokio::fs::read_dir(from).await.map_err(folder)?;
    while let Some(entry) = entries.next_entry().await.map_err(folder)? {
        let path = entry.path();
        let id = path.file_stem().and_then(|stem| stem.to_str());
        if let Some(id) = id.filter(|id| is_id(id)) {
            polyio::copy(&path, library.picture_path(id))
                .await
                .map_err(folder)?;
        }
    }
    // Last, as the list is what says the copy is complete
    polyio::copy(&list, library.dir.join(LIST_FILE))
        .await
        .map_err(folder)?;
    Ok(())
}

/// The last part of the picture's address, which is the name Mojang gives it
pub fn texture_hash(url: &str) -> Option<String> {
    let url = reqwest::Url::parse(url).ok()?;
    let last = url.path_segments()?.next_back()?.to_string();
    is_texture(&last).then_some(last)
}

pub fn worn_skin(profile: &MojangFullPlayerProfile) -> Option<&MojangSkin> {
    profile
        .skins
        .iter()
        .find(|skin| skin.state.eq_ignore_ascii_case("ACTIVE"))
}

const PROFILE_TTL: Duration = Duration::from_secs(60);
type Profiles = HashMap<Uuid, (std::time::Instant, MojangFullPlayerProfile)>;
static PROFILES: LazyLock<Mutex<Profiles>> = LazyLock::new(Mutex::default);

fn profiles() -> std::sync::MutexGuard<'static, Profiles> {
    PROFILES.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn remember(account: Uuid, profile: &MojangFullPlayerProfile) {
    profiles().insert(account, (std::time::Instant::now(), profile.clone()));
    // The avatar everywhere else in the launcher reads this copy
    oneclient_mc::store_profile_view(&account.to_string(), profile.clone()).await;
}

async fn token(state: &LauncherState, account: Uuid) -> SkinResult<String> {
    let account = state
        .auth
        .account_for_launch(account)
        .await
        .map_err(|err| {
            tracing::warn!("could not renew the Minecraft login for a skin: {err}");
            SkinError::Unreachable
        })?;
    if !account.is_microsoft() {
        return Err(SkinError::SignIn);
    }
    if account.needs_sign_in() || account.access_token.is_empty() {
        return Err(SkinError::Expired);
    }
    Ok(account.access_token)
}

fn mojang(err: McError) -> SkinError {
    tracing::warn!("Mojang turned a skin request down: {err}");
    match err.http_status() {
        Some(401 | 403) => SkinError::Expired,
        Some(404) => SkinError::NoProfile,
        Some(429) => SkinError::Limited,
        Some(400) => {
            let McError::MinecraftStatus { body, .. } = &err else {
                return SkinError::Refused;
            };
            serde_json::from_str::<Value>(body)
                .ok()
                .and_then(|body| Some(body.get("errorMessage")?.as_str()?.trim().to_string()))
                .filter(|reason| !reason.is_empty())
                .map_or(SkinError::Refused, |reason| {
                    SkinError::RefusedBecause(reason.chars().take(200).collect())
                })
        }
        _ => SkinError::Unreachable,
    }
}

/// The account's skins and capes, asked for at most once a minute
pub async fn profile(state: &LauncherState, account: Uuid) -> SkinResult<MojangFullPlayerProfile> {
    let known = profiles()
        .get(&account)
        .filter(|(at, _)| at.elapsed() < PROFILE_TTL)
        .map(|(_, profile)| profile.clone());
    if let Some(profile) = known {
        return Ok(profile);
    }
    let token = token(state, account).await?;
    let profile = oneclient_mc::fetch_logged_in_profile_once(&state.services.requester, &token)
        .await
        .map_err(mojang)?;
    remember(account, &profile).await;
    Ok(profile)
}

/// Reads a picture without ever holding more than a skin's worth of it
async fn download(state: &LauncherState, url: &str, from_mojang: bool) -> SkinResult<Vec<u8>> {
    let url = reqwest::Url::parse(url).map_err(|_| SkinError::BadLink)?;
    if url.scheme() != "https" {
        return Err(SkinError::BadLink);
    }
    if from_mojang && url.host_str() != Some(TEXTURE_HOST) {
        return Err(SkinError::Unreachable);
    }
    let failed = if from_mojang {
        SkinError::Unreachable
    } else {
        SkinError::LinkFailed
    };
    let mut response = state
        .services
        .requester
        .http()
        .get(url)
        .timeout(REQUEST_LIMIT)
        .send()
        .await
        .map_err(|_| failed.clone())?;
    if response.url().scheme() != "https" || !response.status().is_success() {
        return Err(failed);
    }
    let mut png = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| failed.clone())? {
        if png.len() + chunk.len() > MAX_SKIN_BYTES {
            return Err(SkinError::TooBig);
        }
        png.extend_from_slice(&chunk);
    }
    checked(&png)?;
    Ok(png)
}

/// Keeps the skin the account wears now, so changing skins never loses the old one
pub async fn keep_worn(state: &LauncherState, account: Uuid) -> SkinResult<Option<Skin>> {
    static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _turn = TURN.lock().await;

    let profile = profile(state, account).await?;
    let Some(worn) = worn_skin(&profile) else {
        return Ok(None);
    };
    let Some(texture) = texture_hash(&worn.url) else {
        return Ok(None);
    };
    let library = library()?;
    if library
        .list()
        .await?
        .iter()
        .any(|skin| skin.texture.as_deref() == Some(texture.as_str()))
    {
        return Ok(None);
    }
    let png = download(state, &worn.url, true).await?;
    library
        .add(
            &png,
            &format!("{}'s skin", profile.username),
            "current",
            Some(worn.variant.clone()),
            Some(texture),
        )
        .await
        .map(Some)
}

/// Sent once and never repeated by itself. After an error the skin may already have changed
pub async fn equip(state: &LauncherState, account: Uuid, id: &str) -> SkinResult<Skin> {
    let library = library()?;
    let skin = library
        .list()
        .await?
        .into_iter()
        .find(|skin| skin.id == id)
        .ok_or(SkinError::Gone)?;
    let png = library.picture(id).await?;
    let token = token(state, account).await?;
    let profile =
        oneclient_mc::upload_skin(&state.services.requester, &token, png, skin.variant.clone())
            .await
            .map_err(|err| {
                profiles().remove(&account);
                mojang(err)
            })?;
    remember(account, &profile).await;
    match worn_skin(&profile).and_then(|worn| texture_hash(&worn.url)) {
        Some(texture) => library.worn_as(id, &texture).await,
        None => Ok(skin),
    }
}

/// None takes the cape off
pub async fn wear_cape(
    state: &LauncherState,
    account: Uuid,
    cape: Option<&str>,
) -> SkinResult<MojangFullPlayerProfile> {
    let token = token(state, account).await?;
    let requester = &state.services.requester;
    let profile = match cape {
        Some(cape) => oneclient_mc::select_cape(requester, &token, cape).await,
        None => oneclient_mc::hide_cape(requester, &token).await,
    }
    .map_err(|err| {
        profiles().remove(&account);
        mojang(err)
    })?;
    remember(account, &profile).await;
    Ok(profile)
}

/// A skin that is already listed is handed back instead of being added again
pub async fn add_from_player(state: &LauncherState, name: &str) -> SkinResult<Skin> {
    let name = name.trim();
    if !(3..=16).contains(&name.len())
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(SkinError::BadName);
    }
    let requester = &state.services.requester;
    let (uuid, name) = oneclient_mc::resolve_username(requester, name)
        .await
        .map_err(|err| match err.http_status() {
            Some(404 | 204) => SkinError::NoPlayer(name.to_string()),
            Some(429) => SkinError::Limited,
            _ => SkinError::Unreachable,
        })?;
    let player = oneclient_mc::fetch_player_profile(requester, &uuid)
        .await
        .map_err(|err| match err.http_status() {
            Some(429) => SkinError::Limited,
            _ => SkinError::Unreachable,
        })?;
    let url = player
        .skin_url
        .ok_or_else(|| SkinError::DefaultSkin(name.clone()))?;
    let texture = texture_hash(&url);
    let library = library()?;
    if let Some(known) = listed_as(library, texture.as_deref()).await? {
        return Ok(known);
    }
    let png = download(state, &url, true).await?;
    let variant = if player.is_slim {
        SkinVariant::Slim
    } else {
        SkinVariant::Classic
    };
    library
        .add(
            &png,
            &format!("{name}'s skin"),
            "username",
            Some(variant),
            texture,
        )
        .await
}

pub async fn add_from_link(state: &LauncherState, link: &str) -> SkinResult<Skin> {
    let url = reqwest::Url::parse(link.trim()).map_err(|_| SkinError::BadLink)?;
    let texture = (url.host_str() == Some(TEXTURE_HOST))
        .then(|| texture_hash(url.as_str()))
        .flatten();
    let library = library()?;
    if let Some(known) = listed_as(library, texture.as_deref()).await? {
        return Ok(known);
    }
    let png = download(state, url.as_str(), false).await?;
    let last = url
        .path_segments()
        .and_then(|mut parts| parts.next_back())
        .unwrap_or_default();
    let name = match last
        .len()
        .checked_sub(4)
        .and_then(|at| last.split_at_checked(at))
    {
        Some((stem, ext)) if ext.eq_ignore_ascii_case(".png") => stem,
        _ => last,
    };
    library.add(&png, name, "url", None, texture).await
}

pub async fn add_from_file(path: &Path) -> SkinResult<Skin> {
    let size = tokio::fs::metadata(path).await.map_err(folder)?.len();
    if size > MAX_SKIN_BYTES as u64 {
        return Err(SkinError::TooBig);
    }
    let png = polyio::read(path).await.map_err(folder)?;
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy())
        .unwrap_or_default();
    library()?.add(&png, &name, "file", None, None).await
}

async fn listed_as(library: &SkinLibrary, texture: Option<&str>) -> SkinResult<Option<Skin>> {
    let Some(texture) = texture else {
        return Ok(None);
    };
    Ok(library
        .list()
        .await?
        .into_iter()
        .find(|skin| skin.texture.as_deref() == Some(texture)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(height: u32, slim: bool) -> Vec<u8> {
        let image = image::RgbaImage::from_fn(64, height, |x, y| {
            let spare = (50..=51).contains(&x) && (16..=19).contains(&y)
                || (54..=55).contains(&x) && (20..=31).contains(&y);
            image::Rgba([90, 120, 200, if slim && spare { 0 } else { 255 }])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    fn library(name: &str) -> SkinLibrary {
        let dir = std::env::temp_dir().join(format!("snowball-skins-{name}-{}", Uuid::new_v4()));
        SkinLibrary::new(dir)
    }

    #[test]
    fn only_skin_sized_pictures_count() {
        assert_eq!(skin_height(&png(64, false)), Some(64));
        assert_eq!(skin_height(&png(32, false)), Some(32));
        assert_eq!(skin_height(&png(128, false)), None);
        assert_eq!(skin_height(b"hello"), None);
        assert_eq!(
            checked(&vec![0; MAX_SKIN_BYTES + 1]),
            Err(SkinError::TooBig)
        );
    }

    #[test]
    fn slim_arms_are_seen_in_the_picture() {
        assert_eq!(detect_variant(&png(64, true)), SkinVariant::Slim);
        assert_eq!(detect_variant(&png(64, false)), SkinVariant::Classic);
        assert_eq!(detect_variant(&png(32, false)), SkinVariant::Classic);
    }

    #[test]
    fn names_are_short_and_printable() {
        assert_eq!(clean_name("  My\u{7} skin\n"), "My skin");
        assert_eq!(clean_name("\n"), "Skin");
        assert_eq!(clean_name(&"a".repeat(80)).len(), SKIN_NAME_MAX);
        assert_eq!(clean_name(&"🧊".repeat(20)).encode_utf16().count(), 32);
    }

    #[test]
    fn hashes_come_from_mojang_addresses() {
        assert_eq!(
            texture_hash("https://textures.minecraft.net/texture/ab12").as_deref(),
            Some("ab12")
        );
        assert_eq!(texture_hash("https://example.com/skin.png"), None);
    }

    #[tokio::test]
    async fn favourites_come_first_then_the_newest() {
        let library = library("order");
        let first = library
            .add(&png(64, false), "First", "file", None, None)
            .await
            .unwrap();
        let second = library
            .add(&png(64, true), "Second", "file", None, None)
            .await
            .unwrap();
        let change = SkinChange {
            favourite: Some(true),
            name: Some("Best".into()),
            ..Default::default()
        };
        library.change(&first.id, change).await.unwrap();

        let skins = library.list().await.unwrap();
        assert_eq!(skins[0].name, "Best");
        assert!(skins[0].favourite);
        assert_eq!(skins[1].id, second.id);
        assert_eq!(skins[1].variant, SkinVariant::Slim);

        library.remove(&first.id).await.unwrap();
        assert_eq!(library.list().await.unwrap().len(), 1);
        assert_eq!(library.picture(&first.id).await, Err(SkinError::Gone));
        let _ = std::fs::remove_dir_all(library.dir());
    }

    #[tokio::test]
    async fn what_the_game_wrote_stays() {
        let library = library("shared");
        let skin = library
            .add(&png(64, false), "One", "file", None, None)
            .await
            .unwrap();
        let path = library.dir().join(LIST_FILE);
        let mut document: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        document["fromTheGame"] = json!(7);
        document["skins"][0]["wheelSlot"] = json!(3);
        document["skins"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "broken"}));
        std::fs::write(&path, document.to_string()).unwrap();

        library.worn_as(&skin.id, "ab12").await.unwrap();

        let document: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(document["fromTheGame"], 7);
        assert_eq!(document["skins"][0]["wheelSlot"], 3);
        assert_eq!(document["skins"][0]["texture"], "ab12");
        assert_eq!(document["skins"][1]["id"], "broken");
        let _ = std::fs::remove_dir_all(library.dir());
    }

    #[tokio::test]
    async fn dropped_pictures_join_the_list_once() {
        let library = library("dropped");
        std::fs::create_dir_all(library.dir()).unwrap();
        std::fs::write(library.dir().join("Cool frog.png"), png(64, false)).unwrap();
        std::fs::write(library.dir().join("photo.png"), png(128, false)).unwrap();
        // Named like an id and brand new, so the game may still be adding it
        std::fs::write(library.dir().join("0123456789ab.png"), png(64, false)).unwrap();

        let skins = library.list().await.unwrap();
        assert_eq!(skins.len(), 1);
        assert_eq!(skins[0].name, "Cool frog");
        assert!(library.dir().join("photo.png").exists());
        assert_eq!(library.list().await.unwrap(), skins);
        let _ = std::fs::remove_dir_all(library.dir());
    }

    #[tokio::test]
    async fn old_skins_are_copied_once() {
        let old = library("old");
        let kept = old
            .add(&png(64, false), "Kept", "file", None, None)
            .await
            .unwrap();
        let new = library("new");
        copy_library(old.dir(), &new).await.unwrap();
        assert_eq!(new.list().await.unwrap(), std::slice::from_ref(&kept));

        new.remove(&kept.id).await.unwrap();
        copy_library(old.dir(), &new).await.unwrap();
        assert!(new.list().await.unwrap().is_empty());
        assert_eq!(old.list().await.unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(old.dir());
        let _ = std::fs::remove_dir_all(new.dir());
    }

    #[tokio::test]
    async fn a_damaged_list_is_kept_beside_the_new_one() {
        let library = library("damaged");
        std::fs::create_dir_all(library.dir()).unwrap();
        std::fs::write(library.dir().join(LIST_FILE), "{oops").unwrap();
        library
            .add(&png(64, false), "One", "file", None, None)
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(library.dir().join("skins.json.damaged")).unwrap(),
            "{oops"
        );
        assert_eq!(library.list().await.unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(library.dir());
    }
}
