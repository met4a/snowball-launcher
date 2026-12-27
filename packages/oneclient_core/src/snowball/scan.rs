//! Reads an instance's mods for things no honest mod needs, such as Discord's login folder
//!
//! A file whose fingerprint matches a published Modrinth release is reported as that instead of
//! being read. Everything else is compared with [`RULES`], and the report always says what was found
//! rather than only giving a verdict

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use oneclient_common::constants::MODRINTH_API_URL;
use oneclient_content::packages::{ContentType, PackageStore};
use oneclient_db::dao::artifact as artifact_dao;
use oneclient_db::models::ClusterId;
use regex::bytes::RegexSet;
use serde::Deserialize;

use crate::LauncherResult;
use crate::state::LauncherState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    Dangerous,
    Suspicious,
    Watch,
    Clean,
    /// A published release, byte for byte
    Known,
}

impl Verdict {
    fn of(score: u32) -> Self {
        match score {
            70.. => Self::Dangerous,
            40.. => Self::Suspicious,
            20.. => Self::Watch,
            _ => Self::Clean,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub title: String,
    pub detail: String,
    /// The class or file inside the jar
    pub place: String,
    weight: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedMod {
    pub file_name: String,
    pub verdict: Verdict,
    pub findings: Vec<Finding>,
    /// Set when the file could not be read
    pub error: Option<String>,
    score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanReport {
    /// The ones worth a look first
    pub mods: Vec<ScannedMod>,
    /// Off when Modrinth could not be asked, so every file was read instead
    pub looked_up: bool,
}

impl ScanReport {
    pub fn count(&self, verdict: Verdict) -> usize {
        self.mods.iter().filter(|m| m.verdict == verdict).count()
    }
}

struct Rule {
    title: &'static str,
    detail: &'static str,
    weight: u32,
    needles: &'static [&'static str],
}

const NETWORK: &str = "Talks to the internet";

/// Any one of these is something a normal mod might do, which is why they carry weights
const RULES: &[Rule] = &[
    Rule {
        title: "Runs other programs",
        detail: "The mod can start programs on your computer. Normal for a few tools, unusual for a client mod.",
        weight: 25,
        needles: &[
            "java/lang/Runtime",
            "getRuntime",
            "java/lang/ProcessBuilder",
        ],
    },
    Rule {
        title: "Uses the command line",
        detail: "It builds command line calls, which is how most stealers run their payload.",
        weight: 30,
        needles: &["cmd.exe", "powershell", "/bin/sh", "cmd /c"],
    },
    Rule {
        title: "Reads Discord login data",
        detail: "It looks inside Discord's own folder, where login tokens are kept. There is no honest reason for a mod to do this.",
        weight: 60,
        needles: &[
            "Local Storage\\leveldb",
            "Local Storage/leveldb",
            "discord\\Local Storage",
            "discordcanary",
            "discordptb",
        ],
    },
    Rule {
        title: "Sends data to a webhook",
        detail: "A webhook address is built into the jar. Stealers use these to send what they take.",
        weight: 55,
        needles: &[
            "discord.com/api/webhooks",
            "discordapp.com/api/webhooks",
            "hooks.slack.com",
        ],
    },
    Rule {
        title: "Touches your Minecraft account",
        detail: "It reads the files or fields that hold your Minecraft session.",
        weight: 45,
        needles: &[
            "launcher_accounts.json",
            "launcher_profiles.json",
            "getAccessToken",
            "getSessionId",
            "MinecraftSessionService",
        ],
    },
    Rule {
        title: "Reads browser data",
        detail: "It goes looking in browser folders, where saved passwords and cookies live.",
        weight: 55,
        needles: &[
            "Login Data",
            "Cookies\\Default",
            "cookies.sqlite",
            "Opera Stable",
            "Chrome\\User Data",
        ],
    },
    Rule {
        title: "Reads the clipboard or screen",
        detail: "It can read what you copy or take screenshots.",
        weight: 15,
        needles: &["getSystemClipboard", "java/awt/Toolkit"],
    },
    Rule {
        title: "Takes screenshots of your desktop",
        detail: "It can capture your whole screen, not just the game.",
        weight: 35,
        needles: &["java/awt/Robot", "createScreenCapture"],
    },
    Rule {
        title: "Loads code from somewhere else",
        detail: "It can pull in code that is not in this file, so what it does can change at any time.",
        weight: 40,
        needles: &["java/net/URLClassLoader", "defineClass"],
    },
    Rule {
        title: "Makes itself start with Windows",
        detail: "It writes to the places Windows uses to start programs at boot.",
        weight: 50,
        needles: &["CurrentVersion\\Run", "schtasks", "reg add", "Startup\\"],
    },
    Rule {
        title: NETWORK,
        detail: "Plenty of mods do. It only matters together with the other findings.",
        weight: 5,
        needles: &[
            "java/net/HttpURLConnection",
            "java/net/URL",
            "okhttp3",
            "java/net/Socket",
        ],
    },
    Rule {
        title: "Hides text from you",
        detail: "Strings are encrypted or encoded, which is how a mod hides what it is really doing.",
        weight: 20,
        needles: &["javax/crypto/Cipher", "AES/CBC", "Base64$Decoder"],
    },
    Rule {
        title: "Hides files it writes",
        detail: "It marks files as hidden after writing them.",
        weight: 30,
        needles: &["setAttribute(\"dos:hidden\"", "attrib +h"],
    },
];

/// Every needle in one pass, with the rule each belongs to
static NEEDLES: LazyLock<(RegexSet, Vec<(usize, &'static str)>)> = LazyLock::new(|| {
    let needles: Vec<(usize, &'static str)> = RULES
        .iter()
        .enumerate()
        .flat_map(|(rule, r)| r.needles.iter().map(move |needle| (rule, *needle)))
        .collect();
    let set = RegexSet::new(
        needles
            .iter()
            .map(|(_, needle)| format!("(?-u){}", regex::escape(needle))),
    )
    .expect("escaped needles are valid patterns");
    (set, needles)
});

const MOD_DESCRIPTIONS: &[&str] = &[
    "fabric.mod.json",
    "quilt.mod.json",
    "META-INF/mods.toml",
    "META-INF/neoforge.mods.toml",
    "mcmod.info",
];

/// Checks every mod of an instance, including files dropped into its folder by hand
pub async fn scan_cluster_mods(
    state: &LauncherState,
    cluster_id: ClusterId,
) -> LauncherResult<ScanReport> {
    let paths = mod_files(state, cluster_id).await?;
    let ours: HashSet<String> = oneclient_net::shipped_mods()
        .map(|jar| polyio::sha1_bytes(&jar))
        .collect();

    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let hash = polyio::sha1_file(&path).await.ok();
        files.push((path, hash));
    }

    let unknown: Vec<&str> = files
        .iter()
        .filter_map(|(_, hash)| hash.as_deref())
        .filter(|hash| !ours.contains(*hash))
        .collect();
    let published = match published_hashes(state, &unknown).await {
        Ok(hashes) => Some(hashes),
        Err(err) => {
            tracing::info!("could not look mods up on Modrinth, reading every file instead: {err}");
            None
        }
    };

    let mut mods = Vec::with_capacity(files.len());
    for (path, hash) in &files {
        let known = hash.as_ref().is_some_and(|hash| {
            ours.contains(hash) || published.as_ref().is_some_and(|set| set.contains(hash))
        });
        mods.push(if known {
            ScannedMod {
                file_name: file_name(path),
                verdict: Verdict::Known,
                findings: Vec::new(),
                error: None,
                score: 0,
            }
        } else {
            scan_jar(path).await
        });
    }
    mods.sort_by(|a, b| {
        a.verdict
            .cmp(&b.verdict)
            .then(b.score.cmp(&a.score))
            .then_with(|| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()))
    });

    Ok(ScanReport {
        mods,
        looked_up: published.is_some(),
    })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_jar(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
}

async fn mod_files(state: &LauncherState, cluster_id: ClusterId) -> LauncherResult<Vec<PathBuf>> {
    let cluster = state.clusters.get(cluster_id).await?;
    let linked = PackageStore::list_linked_artifacts(cluster_id, &state.services.content()).await?;

    let mut paths = Vec::new();
    let mut names = HashSet::new();
    for item in linked
        .into_iter()
        .filter(|item| item.content_type == ContentType::Mod)
    {
        if let Some(row) =
            artifact_dao::get_artifact_by_hash(&state.services.db, &item.hash).await?
        {
            paths.push(PathBuf::from(row.path));
            names.insert(item.cluster_file_name.to_lowercase());
        }
    }

    // A mod a launch copied into the folder is already in the list above
    let folder = oneclient_common::paths::cluster_mods_dir(&cluster.folder_name)?;
    if let Ok(mut entries) = tokio::fs::read_dir(&folder).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_jar(&name) && !names.contains(&name.to_lowercase()) {
                paths.push(entry.path());
            }
        }
    }
    Ok(paths)
}

async fn published_hashes(
    state: &LauncherState,
    hashes: &[&str],
) -> LauncherResult<HashSet<String>> {
    if hashes.is_empty() {
        return Ok(HashSet::new());
    }
    #[derive(Deserialize)]
    struct Version {}

    let url = format!("{MODRINTH_API_URL}/v2/version_files").parse()?;
    let found: HashMap<String, Version> = state
        .services
        .requester
        .send_json(
            reqwest::Method::POST,
            url,
            Some(serde_json::json!({ "hashes": hashes, "algorithm": "sha1" })),
            &[],
        )
        .await?;
    Ok(found.into_keys().collect())
}

async fn scan_jar(path: &Path) -> ScannedMod {
    let inner_jars = AtomicUsize::new(0);
    let entries = polyio::read_zip_file_entries(path, |name| {
        if is_jar(name) {
            inner_jars.fetch_add(1, Ordering::Relaxed);
        }
        MOD_DESCRIPTIONS.contains(&name) || is_readable(name)
    })
    .await;

    let file_name = file_name(path);
    let entries = match entries {
        Ok(entries) => entries,
        Err(err) => {
            return ScannedMod {
                file_name,
                verdict: Verdict::Watch,
                findings: Vec::new(),
                error: Some(err.to_string()),
                score: 0,
            };
        }
    };

    let inner_jars = inner_jars.into_inner();
    let name = file_name.clone();
    let findings =
        tokio::task::spawn_blocking(move || find_in_entries(&name, &entries, inner_jars))
            .await
            .unwrap_or_default();
    let score = findings.iter().map(|finding| finding.weight).sum();
    ScannedMod {
        file_name,
        verdict: Verdict::of(score),
        findings,
        error: None,
        score,
    }
}

fn is_readable(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|ext| {
        ["class", "json", "txt", "properties", "js"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

fn find_in_entries(
    file_name: &str,
    entries: &[(String, Vec<u8>)],
    inner_jars: usize,
) -> Vec<Finding> {
    let (set, needles) = &*NEEDLES;
    let mut hits: Vec<Option<Finding>> = RULES.iter().map(|_| None).collect();

    for (name, data) in entries.iter().filter(|(name, _)| is_readable(name)) {
        for index in set.matches(data) {
            let (rule, needle) = needles[index];
            if hits[rule].is_none() {
                hits[rule] = Some(Finding {
                    title: RULES[rule].title.to_owned(),
                    detail: RULES[rule].detail.to_owned(),
                    place: format!("{name} ({needle})"),
                    weight: RULES[rule].weight,
                });
            }
        }
    }

    let mut findings: Vec<Finding> = hits.into_iter().flatten().collect();
    if findings.len() == 1 && findings[0].title == NETWORK {
        findings.clear();
    }
    if inner_jars > 3 {
        findings.push(Finding {
            title: "Packs other jars inside".to_owned(),
            detail: format!(
                "{inner_jars} jars are bundled inside this one. Usual for big mods, worth knowing about for small ones."
            ),
            place: file_name.to_owned(),
            weight: 10,
        });
    }

    let described = entries
        .iter()
        .any(|(name, _)| MOD_DESCRIPTIONS.contains(&name.as_str()));
    if !described && entries.iter().any(|(name, _)| name.ends_with(".class")) {
        findings.push(Finding {
            title: "Not a normal mod file".to_owned(),
            detail:
                "The jar has code but no mod description, so no loader would load it on its own."
                    .to_owned(),
            place: file_name.to_owned(),
            weight: 25,
        });
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, text: &str) -> (String, Vec<u8>) {
        (
            name.to_owned(),
            [b"\xca\xfe\xba\xbe\xff", text.as_bytes()].concat(),
        )
    }

    fn verdict(findings: &[Finding]) -> Verdict {
        Verdict::of(findings.iter().map(|f| f.weight).sum())
    }

    #[test]
    fn a_mod_that_only_uses_the_internet_is_clean() {
        let findings = find_in_entries(
            "a.jar",
            &[
                entry("fabric.mod.json", "{}"),
                entry("A.class", "java/net/URL"),
            ],
            0,
        );
        assert_eq!(findings, []);
    }

    #[test]
    fn reading_discord_tokens_and_a_webhook_is_dangerous() {
        let findings = find_in_entries(
            "a.jar",
            &[
                entry("fabric.mod.json", "{}"),
                entry("A.class", "discord\\Local Storage"),
                entry("B.class", "https://discord.com/api/webhooks/1/x"),
            ],
            0,
        );
        assert_eq!(verdict(&findings), Verdict::Dangerous);
        assert!(findings[0].place.starts_with("A.class"));
    }

    #[test]
    fn code_without_a_mod_description_is_worth_a_look() {
        let findings = find_in_entries("a.jar", &[entry("A.class", "hello")], 0);
        assert_eq!(verdict(&findings), Verdict::Watch);
    }

    #[test]
    fn verdicts_sort_with_the_worst_first() {
        let mut verdicts = [
            Verdict::Known,
            Verdict::Watch,
            Verdict::Dangerous,
            Verdict::Clean,
        ];
        verdicts.sort();
        assert_eq!(verdicts[0], Verdict::Dangerous);
        assert_eq!(verdicts[3], Verdict::Known);
    }

    #[test]
    fn every_needle_is_found_by_its_own_rule() {
        for (rule, r) in RULES.iter().enumerate() {
            for needle in r.needles {
                let (set, needles) = &*NEEDLES;
                assert!(
                    set.matches(needle.as_bytes())
                        .iter()
                        .any(|index| needles[index].0 == rule),
                    "{needle}"
                );
            }
        }
    }
}
