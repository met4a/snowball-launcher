//! The Snowball launcher that came before this one. Its instances stay as they are, only copies
//! come over

use std::cmp::Reverse;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::LauncherResult;
use oneclient_common::domain::GameLoader;
use oneclient_common::paths;

use super::{ImportTarget, MigrationDetection, MigrationSource, SourceInstance};

/// Mods come from the packs here, and the rest is made again by the game
const IMPORT_EXCLUDE_TOP: &[&str] = &["mods", "logs", "crash-reports", ".fabric"];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InstanceFile {
    #[serde(default)]
    pub name: String,
    pub minecraft_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    #[serde(default)]
    pub java: Java,
    #[serde(default)]
    pub memory: Memory,
    #[serde(default)]
    pub jvm_args: Vec<String>,
    #[serde(default)]
    pub window: Window,
    #[serde(default)]
    pub timestamps: Timestamps,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Java {
    pub required_major: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Memory {
    pub max_mb: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Window {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fullscreen: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Timestamps {
    pub last_played: Option<String>,
    pub total_play_ms: u64,
}

fn instances_dir(root: &Path) -> PathBuf {
    root.join("instances")
}

pub(super) fn game_dir(root: &Path, folder_name: &str) -> PathBuf {
    instances_dir(root).join(folder_name).join("minecraft")
}

/// The old launcher calls both kinds of Fabric "fabric"
pub(super) fn loader_of(file: &InstanceFile) -> Option<GameLoader> {
    let loader = file.loader.parse().ok()?;
    let old_minecraft = file
        .minecraft_version
        .strip_prefix("1.")
        .and_then(|rest| rest.split('.').next()?.parse::<u32>().ok())
        .is_some_and(|minor| minor < 14);
    Some(match loader {
        GameLoader::Fabric if old_minecraft => GameLoader::LegacyFabric,
        loader => loader,
    })
}

#[tracing::instrument]
pub async fn detect() -> LauncherResult<Option<MigrationDetection>> {
    let Some(root) = paths::previous_launcher_dir() else {
        return Ok(None);
    };
    let instances = find_instances(&root).await;
    tracing::info!(
        instances = instances.len(),
        "found the previous Snowball launcher"
    );

    Ok(Some(MigrationDetection {
        source: MigrationSource::Snowball,
        root,
        instances,
    }))
}

/// Every instance with the name of its folder, the last played one first. A folder without a
/// readable instance file is left out
pub(super) async fn read_instances(root: &Path) -> Vec<(String, InstanceFile)> {
    let Ok(mut entries) = tokio::fs::read_dir(instances_dir(root)).await else {
        return Vec::new();
    };
    let mut found = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(folder_name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(text) = tokio::fs::read(entry.path().join("instance.json")).await else {
            continue;
        };
        let file = match serde_json::from_slice::<InstanceFile>(&text) {
            Ok(file) => file,
            Err(err) => {
                tracing::warn!("skipping an instance that can't be read: {err}");
                continue;
            }
        };
        found.push((folder_name, file));
    }
    found.sort_by_cached_key(|(folder_name, file)| {
        (
            Reverse(file.timestamps.last_played.clone()),
            folder_name.clone(),
        )
    });
    found
}

async fn find_instances(root: &Path) -> Vec<SourceInstance> {
    let mut found = Vec::new();
    for (folder_name, file) in read_instances(root).await {
        let Some(mc_loader) = loader_of(&file) else {
            continue;
        };
        let has_game_dir = polyio::dir_has_content(&game_dir(root, &folder_name)).await;
        found.push(SourceInstance {
            instance_id: 0,
            folder_name,
            mc_version: file.minecraft_version,
            target_mc_version: None,
            mc_loader,
            target_mc_loader: None,
            categories: Vec::new(),
            has_game_dir,
        });
    }
    found
}

#[tracing::instrument(skip(state, target))]
pub async fn import_game_dir(
    state: &std::sync::Arc<crate::LauncherState>,
    folder_name: &str,
    target: ImportTarget,
) -> LauncherResult<()> {
    let Some(root) = paths::previous_launcher_dir() else {
        return Ok(());
    };
    let src = game_dir(&root, folder_name);
    if !src.is_dir() {
        tracing::warn!(
            folder_name,
            "old instance folder missing; nothing to import"
        );
        return Ok(());
    }

    let dest = match &target {
        ImportTarget::Shared => paths::shared_minecraft_dir()?,
        ImportTarget::Dedicated { new_cluster_id } => {
            let cluster = state.clusters.get(*new_cluster_id).await?;
            let dir = cluster.dir()?;
            polyio::create_dir_all(&dir).await?;
            // Mark dedicated so game_dir() resolves to this cluster's own dir
            polyio::write(cluster.dedicated_marker()?, Vec::new()).await?;
            dir
        }
    };

    polyio::create_dir_all(&dest).await?;
    polyio::copy_dir(&src, &dest, IMPORT_EXCLUDE_TOP).await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lists_the_last_played_instance_first_and_skips_what_it_cannot_read() {
        let root = polyio::tempdir().await.unwrap();
        let root = root.dir_path();
        let instance = |folder: &str, json: &str| {
            let dir = instances_dir(root).join(folder);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("instance.json"), json).unwrap();
            dir
        };
        instance(
            "Never",
            r#"{"minecraftVersion":"26.2","loader":"fabric","timestamps":{"created":"2026-12-20T10:00:00.000Z","lastPlayed":null}}"#,
        );
        instance(
            "Older",
            r#"{"minecraftVersion":"1.8.9","loader":"fabric","timestamps":{"lastPlayed":"2026-12-01T10:00:00.000Z"}}"#,
        );
        let newest = instance(
            "Newest",
            r#"{"minecraftVersion":"1.21.11","loader":"fabric","timestamps":{"lastPlayed":"2026-12-26T10:00:00.000Z"}}"#,
        );
        std::fs::create_dir_all(newest.join("minecraft/saves")).unwrap();
        instance("Damaged", "{");
        std::fs::create_dir_all(instances_dir(root).join("_QUARANTINE")).unwrap();

        let found = find_instances(root).await;

        let names: Vec<_> = found.iter().map(|i| i.folder_name.as_str()).collect();
        assert_eq!(names, ["Newest", "Older", "Never"]);
        let loaders = [
            GameLoader::Fabric,
            GameLoader::LegacyFabric,
            GameLoader::Fabric,
        ];
        assert_eq!([0, 1, 2].map(|i: usize| found[i].mc_loader), loaders);
        assert!(found[0].has_game_dir && !found[1].has_game_dir);
    }
}
