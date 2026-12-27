mod launcher;

pub mod data_dir;

pub use launcher::{
    DEFAULT_LIVE_LOG_LINES, LaunchBehaviour, LauncherSettings, ViewLayout, ViewState,
};
pub use oneclient_cluster::{
    GameSettingsProfile, PackageUpdateMode, ProfileUpdate, SettingsOsExtra,
};
pub use oneclient_common::Resolution;

pub mod store;

/// Pushed down by the composition layer on every settings change so the HTTP
/// client never reaches back into global settings (and thus into its own owner)
#[must_use]
pub fn net_config(settings: &LauncherSettings) -> oneclient_net::NetConfig {
    oneclient_net::NetConfig {
        nightly_bundles: settings.nightly_bundles,
        ..oneclient_net::NetConfig::default().with_overrides(
            settings.curseforge_api_key.as_deref(),
            settings.modrinth_api_key.as_deref(),
            settings.custom_api_endpoint.as_deref(),
            settings.custom_meta_url_base.as_deref(),
        )
    }
}

/// CurseForge answers nothing without a key, which comes from the build or from the settings
#[must_use]
pub fn has_curseforge_key(settings: &LauncherSettings) -> bool {
    !net_config(settings).curseforge_api_key.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_in_the_settings_opens_curseforge() {
        let mut settings = LauncherSettings::default();
        let built_in = !oneclient_common::constants::CURSEFORGE_API_KEY.is_empty();
        assert_eq!(has_curseforge_key(&settings), built_in);

        settings.curseforge_api_key = Some("  ".to_string());
        assert_eq!(has_curseforge_key(&settings), built_in);

        settings.curseforge_api_key = Some("key".to_string());
        assert!(has_curseforge_key(&settings));
    }
}
