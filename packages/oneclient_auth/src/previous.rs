//! Takes over the sign-ins of the Snowball launcher that came before this one, so that updating
//! from it signs nobody out. Both use the same Microsoft app, so its refresh tokens keep working

use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::data::{AccountKind, MinecraftAccount};
use crate::offline::offline_account;

pub(crate) struct Previous {
    pub accounts: Vec<MinecraftAccount>,
    /// The account that was picked there
    pub selected: Option<Uuid>,
}

/// `None` when there is nothing to take over, or when it can't be opened yet
pub(crate) fn read() -> Option<Previous> {
    // A developer's own build has no business with the sign-ins of the installed launcher
    if cfg!(debug_assertions) {
        return None;
    }
    let home = oneclient_common::paths::previous_launcher_dir()?;
    let key = oneclient_common::paths::previous_launcher_key_file()?;
    read_at(&home, &key)
}

#[derive(Deserialize)]
struct AccountsFile {
    accounts: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldAccount {
    id: String,
    r#type: String,
    name: String,
    uuid: Uuid,
    refresh_token: Option<String>,
    session: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldSession {
    access_token: String,
    /// Milliseconds, written by JavaScript, which has no whole numbers of its own
    expires_at: f64,
}

fn read_at(home: &Path, key_file: &Path) -> Option<Previous> {
    let file: AccountsFile = read_json(&home.join("accounts.json"))?;
    let old: Vec<OldAccount> = file
        .accounts
        .into_iter()
        .filter_map(|account| serde_json::from_value(account).ok())
        .collect();

    let signed_in = old.iter().any(|account| account.refresh_token.is_some());
    let key = electron::key(key_file);
    if signed_in && key.is_none() {
        tracing::warn!("the previous launcher's sign-ins can't be opened");
        return None;
    }

    let picked = read_json::<serde_json::Value>(&home.join("settings.json")).and_then(|settings| {
        Some(
            settings["accounts"]["selectedAccountId"]
                .as_str()?
                .to_owned(),
        )
    });
    let selected = old
        .iter()
        .find(|account| Some(&account.id) == picked.as_ref())
        .map(|account| account.uuid);

    let accounts: Vec<_> = old
        .into_iter()
        .filter_map(|account| convert(account, key.as_ref()))
        .collect();
    Some(Previous {
        selected: selected.filter(|id| accounts.iter().any(|account| account.id == *id)),
        accounts,
    })
}

fn convert(old: OldAccount, key: Option<&electron::Key>) -> Option<MinecraftAccount> {
    if old.r#type == "offline" {
        return Some(offline_account(old.name));
    }
    let open = |secret: &str| electron::decrypt(key?, secret);

    let refresh_token = open(old.refresh_token.as_deref()?)?;
    // Without one the token is renewed at the first chance, like any that ran out
    let session = old
        .session
        .as_deref()
        .and_then(open)
        .and_then(|session| serde_json::from_str::<OldSession>(&session).ok());
    let (access_token, expires) = session
        .and_then(|session| {
            let expires = DateTime::<Utc>::from_timestamp_millis(session.expires_at as i64)?;
            Some((session.access_token, expires))
        })
        .unwrap_or((String::new(), DateTime::UNIX_EPOCH));

    Some(MinecraftAccount {
        id: old.uuid,
        username: old.name,
        access_token,
        refresh_token,
        expires,
        kind: AccountKind::Microsoft,
        signed_out: false,
    })
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Electron's `safeStorage`: one key per app, encrypted for the Windows user, and AES-256-GCM
/// under that key for every value
#[cfg(windows)]
mod electron {
    use std::path::Path;

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};

    pub(super) type Key = LessSafeKey;

    const KEY_PREFIX: &[u8] = b"DPAPI";
    const VALUE_PREFIX: &[u8] = b"v10";

    pub(super) fn key(file: &Path) -> Option<Key> {
        let state: serde_json::Value = super::read_json(file)?;
        let stored = STANDARD
            .decode(state["os_crypt"]["encrypted_key"].as_str()?)
            .ok()?;
        let key = crate::vault::unprotect(stored.strip_prefix(KEY_PREFIX)?)?;
        Some(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &key).ok()?))
    }

    pub(super) fn decrypt(key: &Key, value: &str) -> Option<String> {
        let stored = STANDARD.decode(value).ok()?;
        let (nonce, sealed) = stored
            .strip_prefix(VALUE_PREFIX)?
            .split_at_checked(NONCE_LEN)?;
        let mut buffer = sealed.to_vec();
        let plain = key
            .open_in_place(
                Nonce::try_assume_unique_for_key(nonce).ok()?,
                Aad::empty(),
                &mut buffer,
            )
            .ok()?;
        String::from_utf8(plain.to_vec()).ok()
    }
}

/// The previous launcher kept its key in the keychain here, which can't be read without a prompt
#[cfg(not(windows))]
mod electron {
    pub(super) struct Key;

    pub(super) fn key(_: &std::path::Path) -> Option<Key> {
        None
    }

    pub(super) fn decrypt(_: &Key, _: &str) -> Option<String> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use polyio::testing::ScratchDir;
    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    use serde_json::json;

    use super::*;

    const KEY: [u8; 32] = [7; 32];
    const STEVE: &str = "8667ba71-b85a-4004-af54-457a9734eed7";

    fn sealed(plain: &str) -> String {
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &KEY).unwrap());
        let mut buffer = plain.as_bytes().to_vec();
        key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key([3; 12]),
            Aad::empty(),
            &mut buffer,
        )
        .unwrap();
        STANDARD.encode([b"v10".as_slice(), &[3; 12], &buffer].concat())
    }

    fn previous(accounts: &serde_json::Value) -> ScratchDir {
        let dir = ScratchDir::new("previous-sign-ins");
        let protected = crate::vault::protect(&KEY).unwrap();
        let key = STANDARD.encode([b"DPAPI".as_slice(), &protected].concat());
        let write = |name: &str, value: serde_json::Value| {
            std::fs::write(dir.path().join(name), value.to_string()).unwrap();
        };
        write("Local State", json!({"os_crypt": {"encrypted_key": key}}));
        write(
            "accounts.json",
            json!({"schemaVersion": 1, "accounts": accounts}),
        );
        write(
            "settings.json",
            json!({"accounts": {"selectedAccountId": "b"}}),
        );
        dir
    }

    fn read_in(dir: &ScratchDir) -> Option<Previous> {
        read_at(dir.path(), &dir.path().join("Local State"))
    }

    #[test]
    fn every_account_comes_over_with_the_one_that_was_picked() {
        let session = r#"{"accessToken":"access","xuid":"1","expiresAt":1900000000000}"#;
        let dir = previous(&json!([
            {"id": "a", "type": "msa", "name": "Alex", "uuid": Uuid::nil(),
             "refreshToken": sealed("refresh-alex")},
            {"id": "b", "type": "msa", "name": "Steve", "uuid": STEVE,
             "refreshToken": sealed("refresh-steve"), "session": sealed(session)},
            {"id": "c", "type": "offline", "name": "Lan", "uuid": Uuid::nil()},
        ]));

        let previous = read_in(&dir).unwrap();
        let steve: Uuid = STEVE.parse().unwrap();
        assert_eq!(previous.selected, Some(steve));
        assert_eq!(previous.accounts.len(), 3);

        let alex = &previous.accounts[0];
        assert_eq!(alex.refresh_token, "refresh-alex");
        assert!(alex.is_expired() && !alex.needs_sign_in());

        let steve = &previous.accounts[1];
        assert_eq!(steve.refresh_token, "refresh-steve");
        assert_eq!(steve.access_token, "access");
        assert!(!steve.is_expired());

        assert!(previous.accounts[2].is_offline());
    }

    #[test]
    fn one_damaged_account_does_not_cost_the_others() {
        let dir = previous(&json!([
            {"id": "a", "type": "msa", "name": "Alex", "uuid": Uuid::nil(), "refreshToken": "AAAA"},
            {"id": 5},
            {"id": "b", "type": "msa", "name": "Steve", "uuid": STEVE,
             "refreshToken": sealed("refresh-steve")},
        ]));
        let accounts = read_in(&dir).unwrap().accounts;
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].username, "Steve");
    }

    #[test]
    fn without_the_key_it_is_tried_again_later() {
        let dir = previous(&json!([
            {"id": "b", "type": "msa", "name": "Steve", "uuid": STEVE,
             "refreshToken": sealed("refresh-steve")},
        ]));
        std::fs::remove_file(dir.path().join("Local State")).unwrap();
        assert!(read_in(&dir).is_none());
    }

    /// Reads what a real Electron wrote. The folder is made by a script, with made-up accounts
    #[test]
    #[ignore = "needs a folder written by Electron in SNOWBALL_ELECTRON_SAMPLE"]
    fn a_folder_written_by_electron_opens() {
        let dir = std::path::PathBuf::from(std::env::var("SNOWBALL_ELECTRON_SAMPLE").unwrap());
        let previous = read_at(&dir, &dir.join("Local State")).unwrap();
        assert_eq!(previous.accounts[0].refresh_token, "made-up refresh token");
        assert_eq!(previous.accounts[0].access_token, "made-up access token");
    }
}
