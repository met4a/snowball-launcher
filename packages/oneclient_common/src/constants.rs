pub const DUMMY_REPLACE_NEWLINE: &str = "\n";

pub const MICROSOFT_CLIENT_ID: &str = "02d2d854-5423-43b6-b9b0-e896b8954d3f";
pub const MINECRAFT_SCOPES: &str = "XboxLive.signin offline_access";
/// CurseForge issues keys per project, so builds supply their own. Players can also set one in
/// Settings > APIs
pub const CURSEFORGE_API_KEY: &str = match option_env!("SNOWBALL_CURSEFORGE_API_KEY") {
    Some(key) => key,
    None => "",
};
pub const DISCORD_CLIENT_ID: &str = "1561264139572215929";

pub const MODRINTH_API_URL: &str = "https://api.modrinth.com";
pub const MODRINTH_CDN_PREFIX: &str = "https://cdn.modrinth.com/data/";
pub const CURSEFORGE_API_URL: &str = "https://api.curseforge.com/v1";
pub const CURSEFORGE_GAME_ID: u32 = 432;
pub const METADATA_API_URL: &str = "https://launcher-meta.modrinth.com";
pub const LEGACY_FABRIC_META_URL: &str = "https://meta.legacyfabric.net/v2";
pub const MCLOGS_API_URL: &str = "https://api.mclo.gs/1";
pub const SKYCLIENT_BASE_URL: &str =
    "https://raw.githubusercontent.com/SkyblockClient/SkyblockClient-REPO/refs/heads/main/v1";
/// Not a real host: `oneclient_net` answers it with the catalogue built into the launcher
pub const META_URL_BASE: &str = "https://catalog.snowballclient.internal";
pub const TOS_URL: &str = "https://snowball.krakensmp.xyz/terms.html";
pub const PRIVACY_URL: &str = "https://snowball.krakensmp.xyz/privacy.html";
pub const PLUS_BACKEND_URL: &str = "https://plus.polyfrost.org";

/// Global chat, player counts, ranks and capes
pub const SNOWBALL_CHAT_URL: &str = "https://snowball-chat.snowball-mc.workers.dev";

pub const SUPPORT_URL: &str = "https://github.com/met4a/snowball-client/issues/new";

pub const SENTRY_DSN: &str = match option_env!("ONECLIENT_SENTRY_DSN") {
    Some(dsn) => dsn,
    None => "",
};

pub const LAUNCHER_LABEL: &str = concat!(
    "Snowball Client v",
    env!("CARGO_PKG_VERSION"),
    cfg_select! {
        debug_assertions => " (debug)",
        _ => " (release)"
    }
);

pub const TARGET_OS: &str = cfg_select! {
    target_os = "windows" => "windows",
    target_os = "macos" => "osx",
    target_os = "linux" => "linux"
};

pub const NATIVE_ARCH: &str = cfg_select! {
    target_arch = "x86" => "32",
    target_arch = "x86_64" => "64",
    _ => "64"
};

pub const JAVA_BIN: &str = if cfg!(windows) { "javaw.exe" } else { "java" };

pub const ARCH_WIDTH: &str = if cfg!(target_pointer_width = "64") {
    "64"
} else {
    "32"
};

pub const LINE_ENDING: &str = if cfg!(windows) { "\r\n" } else { "\n" };
pub const CLASSPATH_SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };
