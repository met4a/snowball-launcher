//! The Snowball launcher that came before this one, read like any other launcher so that all of its
//! instances can come over, not only the one picked during setup

use std::path::{Path, PathBuf};

use oneclient_common::paths;

use super::{ExternalDetection, ExternalInstance, ExternalLauncher, ExternalSettings};
use crate::migration::snowball::{InstanceFile, game_dir, loader_of, read_instances};

/// Written into every instance, so it says nothing about what someone chose
const DEFAULT_WINDOW: (u32, u32) = (1280, 720);

pub fn default_root() -> Option<PathBuf> {
    paths::previous_launcher_dir()
}

pub fn looks_like_root(root: &Path) -> bool {
    root.join("instances").is_dir() && root.join("client").is_dir() && root.join("skins").is_dir()
}

#[tracing::instrument]
pub async fn detect_at(root: &Path) -> ExternalDetection {
    let files = read_instances(root).await;
    let names: Vec<String> = files.iter().map(|(_, file)| file.name.clone()).collect();

    let mut instances = Vec::new();
    for (folder, file) in files {
        let dir = game_dir(root, &folder);
        if !polyio::dir_has_content(&dir).await {
            continue;
        }
        let Some(loader) = loader_of(&file) else {
            continue;
        };
        // A second "Snowball" is told apart by its folder, "Snowball (2)"
        let shared_name = names.iter().filter(|name| **name == file.name).count() > 1;
        let name = if shared_name || file.name.trim().is_empty() {
            folder.clone()
        } else {
            file.name.clone()
        };
        instances.push(ExternalInstance {
            launcher: ExternalLauncher::Snowball,
            id: folder,
            name,
            game_dir: dir,
            loader,
            settings: settings_of(&file),
            played_secs: file.timestamps.total_play_ms / 1000,
            mc_version: file.minecraft_version,
            loader_version: file.loader_version,
            icon: None,
            notes: None,
            groups: Vec::new(),
            linked_pack: None,
            unsupported_loader: None,
            skipped_parts: Vec::new(),
        });
    }

    ExternalDetection {
        launcher: ExternalLauncher::Snowball,
        root: root.to_path_buf(),
        instances,
        problem: None,
    }
}

fn settings_of(file: &InstanceFile) -> ExternalSettings {
    let args = file.jvm_args.join(" ");
    ExternalSettings {
        mem_max: file.memory.max_mb,
        jvm_args: (!args.trim().is_empty()).then_some(args),
        java_major: file.java.required_major,
        resolution: file
            .window
            .width
            .zip(file.window.height)
            .filter(|size| *size != DEFAULT_WINDOW),
        fullscreen: file.window.fullscreen.then_some(true),
        ..ExternalSettings::default()
    }
}

#[cfg(test)]
mod tests {
    use oneclient_common::domain::GameLoader;

    use super::*;

    #[tokio::test]
    async fn every_instance_with_files_is_offered_under_a_name_of_its_own() {
        let root = polyio::tempdir().await.unwrap();
        let root = root.dir_path();
        let instance = |folder: &str, json: &str, played: bool| {
            let dir = root.join("instances").join(folder);
            std::fs::create_dir_all(dir.join("minecraft")).unwrap();
            std::fs::write(dir.join("instance.json"), json).unwrap();
            if played {
                std::fs::write(dir.join("minecraft/options.txt"), "fov:1.0").unwrap();
            }
        };
        instance(
            "Vulkan_sonny",
            r#"{"name":"Vulkan/sonny","minecraftVersion":"1.21.11","loader":"fabric","loaderVersion":"0.19.5",
                "java":{"executable":null,"requiredMajor":null},"memory":{"minMb":1024,"maxMb":7680},
                "jvmArgs":["-Dtest=1","-Dother=2"],"window":{"width":1920,"height":1080,"fullscreen":true},
                "timestamps":{"lastPlayed":"2026-12-27T02:20:22.846Z","totalPlayMs":57598461}}"#,
            true,
        );
        instance(
            "Snowball",
            r#"{"name":"Snowball","minecraftVersion":"26.2","loader":"fabric","loaderVersion":null,
                "window":{"width":1280,"height":720,"fullscreen":false},
                "timestamps":{"lastPlayed":"2026-12-14T07:23:08.521Z","totalPlayMs":10}}"#,
            true,
        );
        instance(
            "Snowball (2)",
            r#"{"name":"Snowball","minecraftVersion":"1.8.9","loader":"fabric"}"#,
            true,
        );
        instance(
            "Empty",
            r#"{"name":"Empty","minecraftVersion":"26.2","loader":"fabric"}"#,
            false,
        );

        let found = detect_at(root).await.instances;

        let names: Vec<_> = found.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Vulkan/sonny", "Snowball", "Snowball (2)"]);
        assert_eq!(found[2].loader, GameLoader::LegacyFabric);
        assert_eq!(found[0].played_secs, 57598);
        assert_eq!(
            found[0].settings,
            ExternalSettings {
                mem_max: Some(7680),
                jvm_args: Some("-Dtest=1 -Dother=2".to_string()),
                resolution: Some((1920, 1080)),
                fullscreen: Some(true),
                ..ExternalSettings::default()
            }
        );
        assert!(found[1].settings.is_empty());
    }
}
