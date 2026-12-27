//! What Snowball adds on top of a plain launcher: global chat, player counts and the mod check

pub mod admin;
pub mod chat;
mod moderation;
pub mod scan;
pub mod skins;

use oneclient_common::constants::SNOWBALL_CHAT_URL;
use serde::Deserialize;

use crate::state::LauncherState;

/// How many people play with Snowball. The server counts who connected, nothing is sent
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PlayerStats {
    pub online: u64,
    pub today: u64,
    pub week: u64,
    pub total: u64,
    /// The banner everyone sees
    pub announcement: Option<String>,
}

pub async fn player_stats(state: &LauncherState) -> crate::LauncherResult<PlayerStats> {
    let url = format!("{SNOWBALL_CHAT_URL}/stats").parse()?;
    let mut stats: PlayerStats = state
        .services
        .requester
        .send_json(reqwest::Method::GET, url, None, &[])
        .await?;
    stats.announcement = stats.announcement.filter(|text| !text.trim().is_empty());
    Ok(stats)
}

/// What the Snowball mod reads to know which launcher started it
pub(crate) fn launch_properties() -> Vec<String> {
    let mut properties = vec![
        format!(
            "-Dsnowball.discordAppId={}",
            oneclient_common::constants::DISCORD_CLIENT_ID
        ),
        format!("-Dsnowball.rank={}", chat::room().snapshot().rank.id()),
    ];
    // The mod looks players up on the same server, so declining the terms turns that off too
    if !oneclient_common::consent::blocks_url(SNOWBALL_CHAT_URL) {
        properties.push(format!("-Dsnowball.chatUrl={SNOWBALL_CHAT_URL}"));
    }
    if let Ok(dir) = oneclient_common::paths::skins_dir() {
        properties.push(format!("-Dsnowball.skinsDir={}", dir.display()));
    }
    properties
}
