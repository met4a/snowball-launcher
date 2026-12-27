//! The staff tools. The chat server says what an account may do and checks every action again, so
//! nothing here decides anything

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::chat::Rank;
use crate::state::LauncherState;

pub const MAX_ANNOUNCEMENT_LENGTH: usize = 300;
pub const MAX_REASON_LENGTH: usize = 140;
pub const LONGEST_MUTE_MINUTES: u32 = 1440;

pub const SEE_PEOPLE: &str = "users.view";
pub const SORT_BUGS: &str = "bugs.triage";
pub const REVIEW_CAPES: &str = "capes.review";
pub const SWITCH_FEATURES: &str = "flags.manage";
pub const MODERATE_CHAT: &str = "chat.moderate";
pub const ANNOUNCE: &str = "chat.announce";
pub const GIVE_RANKS: &str = "ranks.manage";
const EVERYTHING: &str = "everything";

const TOOLS: [&str; 7] = [
    SEE_PEOPLE,
    SORT_BUGS,
    REVIEW_CAPES,
    SWITCH_FEATURES,
    MODERATE_CHAT,
    ANNOUNCE,
    GIVE_RANKS,
];

/// What the server told this account so far. A list is `None` until it was asked for and arrived
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminDesk {
    pub account: Option<uuid::Uuid>,
    /// Empty until the server confirmed the account
    pub permissions: Vec<String>,
    pub flags: BTreeMap<String, bool>,
    pub people: Option<Arc<Vec<Person>>>,
    pub ranked: Option<Arc<Vec<RankHolder>>>,
    pub bugs: Option<Arc<Vec<BugReport>>>,
    pub capes: Option<Arc<Vec<CapeRequest>>>,
    pub lookup: Option<Arc<Lookup>>,
    pub answer: Answer,
    pub(super) announcing: bool,
}

impl AdminDesk {
    pub fn can(&self, permission: &str) -> bool {
        self.permissions
            .iter()
            .any(|held| held == permission || held == EVERYTHING)
    }

    /// Whether there is anything on the admin page for this account
    pub fn has_tools(&self) -> bool {
        TOOLS.iter().any(|tool| self.can(tool))
    }

    pub(super) fn answered(&mut self, ok: bool, message: impl Into<String>) {
        self.answer = Answer {
            number: self.answer.number + 1,
            ok,
            message: message.into(),
        };
    }

    pub(super) fn rank_changed(&mut self, uuid: &str, rank: Rank, history: Vec<GivenRank>) {
        if let Some(lookup) = &mut self.lookup
            && lookup.uuid.as_deref() == Some(uuid)
        {
            let lookup = Arc::make_mut(lookup);
            lookup.rank = rank;
            lookup.given = history.first().cloned();
            lookup.history = history;
        }
    }
}

/// What the server made of the last action, without words when the page shows it already. The
/// number tells one answer from the next
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    pub number: u64,
    pub ok: bool,
    pub message: String,
}

/// Times are milliseconds since 1970, 0 for never
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Person {
    pub uuid: String,
    pub name: String,
    pub rank: Rank,
    pub last: u64,
    pub muted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RankHolder {
    pub uuid: String,
    pub name: String,
    pub rank: Rank,
    pub at: u64,
    /// Empty for the owner, who is set on the server itself
    pub by_name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GivenRank {
    pub rank: Rank,
    pub by_name: String,
    pub at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Lookup {
    pub found: bool,
    pub name: String,
    pub uuid: Option<String>,
    pub rank: Rank,
    pub given: Option<GivenRank>,
    pub history: Vec<GivenRank>,
    pub seen: Option<Seen>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub last: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct BugReport {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub steps: String,
    pub minecraft: String,
    pub loader: String,
    pub snowball: String,
    pub by: String,
    pub at: String,
    pub status: BugStatus,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BugStatus {
    #[default]
    Open,
    Investigating,
    Fixed,
    Duplicate,
    Invalid,
}

impl BugStatus {
    pub const ALL: [Self; 5] = [
        Self::Open,
        Self::Investigating,
        Self::Fixed,
        Self::Duplicate,
        Self::Invalid,
    ];
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct CapeRequest {
    pub uuid: String,
    pub name: String,
    pub pixels: String,
    pub at: u64,
    /// Whether they already wear an approved one
    pub replaces: bool,
}

impl CapeRequest {
    pub const WIDTH: usize = 10;
    pub const HEIGHT: usize = 16;

    /// Up to four frames of 10x16 colours, row by row. A broken design has none
    pub fn frames(&self) -> Vec<Vec<[u8; 3]>> {
        const DIGITS: usize = 6;
        let colour = |hex: &[u8]| {
            let hex = std::str::from_utf8(hex).ok()?;
            let part = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
            Some([part(0)?, part(2)?, part(4)?])
        };
        let frame = Self::WIDTH * Self::HEIGHT * DIGITS;
        self.pixels
            .as_bytes()
            .chunks_exact(frame)
            .take(4)
            .filter_map(|frame| frame.chunks_exact(DIGITS).map(colour).collect())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub enum AdminAction {
    People,
    Ranked,
    Bugs,
    Capes,
    Lookup {
        name: String,
        uuid: String,
    },
    RankSet {
        uuid: String,
        rank: Rank,
    },
    BugStatus {
        id: String,
        status: BugStatus,
    },
    Flag {
        key: String,
        value: bool,
    },
    Mute {
        uuid: String,
        minutes: u32,
    },
    Unmute {
        uuid: String,
    },
    Clear,
    CapeReview {
        uuid: String,
        approve: bool,
        reason: String,
    },
}

/// Who an action is about, from a Minecraft name or an account id
pub async fn find_player(state: &LauncherState, typed: &str) -> Result<(String, String), String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err("Type a Minecraft name first.".into());
    }
    if let Ok(id) = uuid::Uuid::try_parse(typed) {
        return Ok((id.simple().to_string(), typed.to_string()));
    }
    if !(3..=16).contains(&typed.len())
        || !typed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("A Minecraft name has 3 to 16 letters, digits or underscores.".into());
    }
    oneclient_mc::resolve_username(&state.services.requester, typed)
        .await
        .map_err(|err| match err.http_status() {
            Some(404 | 204) => format!("Mojang has no account called {typed}."),
            Some(429) => "Mojang is busy. Try again in a minute.".into(),
            _ => "Mojang did not answer. Try again in a moment.".into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(action: &AdminAction) -> serde_json::Value {
        serde_json::to_value(action).unwrap()
    }

    #[test]
    fn actions_are_spelled_the_way_the_server_reads_them() {
        assert_eq!(
            sent(&AdminAction::People),
            serde_json::json!({ "action": "people" })
        );
        assert_eq!(
            sent(&AdminAction::RankSet {
                uuid: "u".into(),
                rank: Rank::BugHunter
            }),
            serde_json::json!({ "action": "rank-set", "uuid": "u", "rank": "bug_hunter" })
        );
        assert_eq!(
            sent(&AdminAction::BugStatus {
                id: "7".into(),
                status: BugStatus::Fixed
            }),
            serde_json::json!({ "action": "bug-status", "id": "7", "status": "fixed" })
        );
        assert_eq!(
            sent(&AdminAction::CapeReview {
                uuid: "u".into(),
                approve: false,
                reason: "logo".into()
            }),
            serde_json::json!({ "action": "cape-review", "uuid": "u", "approve": false, "reason": "logo" })
        );
    }

    #[test]
    fn only_staff_have_tools() {
        let desk = |permissions: &[&str]| AdminDesk {
            permissions: permissions.iter().map(|p| p.to_string()).collect(),
            ..AdminDesk::default()
        };
        assert!(!desk(&[]).has_tools());
        assert!(!desk(&["base", "bugs.report", "plus.features"]).has_tools());
        assert!(desk(&["base", "bugs.triage"]).has_tools());
        let owner = desk(&["everything"]);
        assert!(owner.can(GIVE_RANKS) && owner.has_tools());
    }

    #[test]
    fn a_cape_is_drawn_only_when_every_pixel_reads() {
        let cape = |pixels: String| CapeRequest {
            pixels,
            ..CapeRequest::default()
        };
        let frame = "ff8000".repeat(160);
        assert_eq!(cape(frame.clone()).frames()[0][0], [255, 128, 0]);
        assert_eq!(cape(frame.repeat(2)).frames().len(), 2);
        assert!(cape("zz".repeat(480)).frames().is_empty());
        assert!(cape("ü".repeat(480)).frames().is_empty());
        assert!(cape("ff".into()).frames().is_empty());
    }
}
