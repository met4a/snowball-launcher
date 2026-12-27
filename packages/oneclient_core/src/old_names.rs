//! Up to 3.0.1 the launcher's own files in game folders were called `.oneclient`. They say which
//! mods and packs in there belong to the launcher, so they are moved to their new names, not dropped

use std::path::{Path, PathBuf};

use oneclient_common::paths;
use oneclient_content::packages::store::manifest;

const OLD_FOLDER: &str = ".oneclient";
const FOLDER: &str = ".snowball";

const FILES: [(&str, &str); 4] = [
    (".oneclient-materialized.json", manifest::MANIFEST_NAME),
    (".oneclient-mods.json", manifest::MODS_MANIFEST_NAME),
    (".oneclient-global.json", manifest::GLOBAL_MANIFEST_NAME),
    (
        ".oneclient-shared-packs.json",
        manifest::SHARED_PACKS_MANIFEST_NAME,
    ),
];

/// Every folder that can hold them: each instance, the shared `.minecraft` and the shared groups
pub(crate) async fn adopt() {
    let mut dirs: Vec<PathBuf> = paths::shared_minecraft_dir().into_iter().collect();
    for parent in [paths::clusters_dir(), paths::shared_groups_dir()] {
        let Ok(parent) = parent else { continue };
        let Ok(mut entries) = polyio::read_dir(parent).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            dirs.push(entry.path());
        }
    }
    for dir in dirs {
        adopt_in(&dir).await;
    }
}

pub(crate) async fn adopt_in(dir: &Path) {
    let old_files = FILES
        .iter()
        .map(|(old, new)| (dir.join(old), dir.join(new)));
    let moves: Vec<_> = old_files
        .chain([(dir.join(OLD_FOLDER), dir.join(FOLDER))])
        .filter(|(old, _)| old.exists())
        .collect();
    if !moves.is_empty() {
        if let Err(err) = polyio::create_hidden_dir(dir.join(FOLDER)).await {
            tracing::warn!(dir = %dir.display(), %err, "could not make the launcher's folder");
            return;
        }
        tracing::info!(dir = %dir.display(), "moving the launcher's own files to their new names");
    }
    for (old, new) in moves {
        if let Err(err) = move_over(&old, &new) {
            tracing::warn!(file = %old.display(), %err, "could not move a file to its new name");
        }
    }
    rename_mappings(&dir.join(".fabric").join("remappedJars"));
}

/// What is at the new place already is the newer one. A file that something holds open is copied,
/// and the old one goes at a later start
fn move_over(old: &Path, new: &Path) -> std::io::Result<()> {
    if old.is_dir() {
        std::fs::create_dir_all(new)?;
        let mut moved = Ok(());
        for entry in std::fs::read_dir(old)?.flatten() {
            // One that is stuck doesn't hold up the others
            moved = move_over(&entry.path(), &new.join(entry.file_name())).and(moved);
        }
        return moved.and_then(|()| std::fs::remove_dir(old));
    }
    if !new.exists() && std::fs::rename(old, new).is_err() {
        std::fs::copy(old, new)?;
    }
    if old.exists() {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// Without its note the game's remapped jar would be made again, which takes a while
fn rename_mappings(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if let Some(rest) = name
            .to_str()
            .and_then(|name| name.strip_prefix("oneclient-"))
            .filter(|rest| rest.ends_with(".mappings"))
        {
            std::fs::rename(entry.path(), dir.join(format!("snowball-{rest}"))).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use oneclient_content::packages::store::manifest::{ManifestEntry, MaterializedManifest};
    use polyio::testing::ScratchDir;

    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort_unstable();
        names
    }

    #[tokio::test]
    async fn an_instance_keeps_what_the_launcher_knew_about_it() {
        let root = ScratchDir::new("old-names");
        let dir = root.path();
        let mods = MaterializedManifest::new(
            7,
            vec![ManifestEntry {
                path: "mods/sodium.jar".into(),
                hash: "abc".into(),
                stamp: None,
            }],
        );
        write(
            &dir.join(".oneclient-mods.json"),
            &serde_json::to_string(&mods).unwrap(),
        );
        write(&dir.join(".oneclient/bundle_overrides.json"), "lock");
        write(&dir.join(".oneclient/merged_overrides/a/b.txt"), "merged");
        write(&dir.join("mods/sodium.jar"), "jar");

        adopt_in(dir).await;

        assert_eq!(names(dir), [".snowball", "mods"]);
        let read = |name: &str| std::fs::read_to_string(dir.join(".snowball").join(name)).unwrap();
        assert_eq!(read("bundle_overrides.json"), "lock");
        assert_eq!(read("merged_overrides/a/b.txt"), "merged");
        let kept = manifest::load(dir, manifest::MODS_MANIFEST_NAME)
            .await
            .unwrap();
        assert!(kept.owns(7, "mods/sodium.jar"));

        adopt_in(dir).await;
        assert_eq!(names(dir), [".snowball", "mods"], "nothing left to do");
    }

    #[tokio::test]
    async fn newer_files_win_over_the_old_ones() {
        let root = ScratchDir::new("old-names-both");
        let dir = root.path();
        write(&dir.join(".oneclient/modpacks.json"), "old");
        write(&dir.join(".oneclient/modpack-icon.png"), "icon");
        write(&dir.join(".snowball/modpacks.json"), "new");

        adopt_in(dir).await;

        assert_eq!(names(dir), [".snowball"]);
        let read = |name: &str| std::fs::read_to_string(dir.join(".snowball").join(name)).unwrap();
        assert_eq!(read("modpacks.json"), "new");
        assert_eq!(read("modpack-icon.png"), "icon");
    }

    #[tokio::test]
    async fn a_folder_without_old_files_is_left_alone() {
        let root = ScratchDir::new("old-names-none");
        write(&root.path().join("options.txt"), "fov:1");
        adopt_in(root.path()).await;
        assert_eq!(names(root.path()), ["options.txt"]);
    }

    #[tokio::test]
    async fn the_remapped_game_jar_is_not_made_again() {
        let root = ScratchDir::new("old-names-mappings");
        let jars = root.path().join(".fabric/remappedJars");
        write(&jars.join("oneclient-1.21.11.mappings"), "intermediary");
        adopt_in(root.path()).await;
        assert_eq!(names(&jars), ["snowball-1.21.11.mappings"]);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn the_folder_is_hidden_in_explorer() {
        use std::os::windows::fs::MetadataExt;

        let root = ScratchDir::new("old-names-hidden");
        write(&root.path().join(".oneclient/modpacks.json"), "[]");
        adopt_in(root.path()).await;
        let folder = std::fs::metadata(root.path().join(".snowball")).unwrap();
        assert_eq!(folder.file_attributes() & 2, 2);
        write(&root.path().join(".snowball/modpacks.json"), "[1]");
    }
}
