use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use uuid::Uuid;

use oneclient_common::paths;

use crate::data::{AccountKind, MinecraftAccount};
use crate::error::{AuthError, AuthResult, MinecraftAuthError};
use crate::offline::{offline_account, validate_offline_username};
use crate::previous::{self, Previous};
use crate::vault;

/// How often a file that can't be opened is tried again. Virus scanners hold files for a moment,
/// most of all right after an update
const READ_RETRIES: usize = 5;
const READ_RETRY_DELAY: Duration = Duration::from_millis(200);

#[derive(Debug, serde::Serialize, serde::Deserialize, Default)]
pub struct CredentialsStore {
    pub users: HashMap<Uuid, MinecraftAccount>,
    pub default_user: Option<Uuid>,
    /// Done once, so an account removed here doesn't come back
    #[serde(default)]
    took_over_previous: bool,
    #[serde(skip)]
    disk_backed: bool,
    /// `None` until the file was read, so one that couldn't be opened is tried again
    #[serde(skip)]
    disk_stamp: Option<(SystemTime, u64)>,
    /// Neither copy could be opened. They are put aside before anything is written over them
    #[serde(skip)]
    unreadable: bool,
}

impl CredentialsStore {
    #[tracing::instrument(level = "debug")]
    pub async fn load() -> AuthResult<Self> {
        let mut store = Self::load_from(&paths::auth_file()?).await;
        if !store.took_over_previous
            && let Some(previous) = previous::read()
        {
            tracing::info!(
                accounts = previous.accounts.len(),
                "taking over the sign-ins of the previous launcher"
            );
            store.take_over(previous);
            if let Err(err) = store.save().await {
                tracing::warn!("failed to save the sign-ins taken over: {err}");
            }
        }
        Ok(store)
    }

    async fn load_from(path: &Path) -> Self {
        let mut disk_stamp = stamp(path);
        let mut read = Self::read(path).await;
        for _ in 0..READ_RETRIES {
            if read.is_some() {
                break;
            }
            tokio::time::sleep(READ_RETRY_DELAY).await;
            disk_stamp = stamp(path);
            read = Self::read(path).await;
        }

        let mut store = if let Some(mut store) = read {
            store.disk_stamp = disk_stamp;
            store
        } else {
            let copy = copy_of(path);
            let second = if copy.exists() {
                Self::read(&copy).await
            } else {
                None
            };
            tracing::warn!(copy = second.is_some(), "the auth file can't be opened");
            let unreadable = second.is_none();
            let mut store = second.unwrap_or_default();
            store.unreadable = unreadable;
            store
        };
        store.disk_backed = true;
        store
    }

    fn take_over(&mut self, previous: Previous) {
        self.took_over_previous = true;
        let first = previous.accounts.first().map(|account| account.id);
        for account in previous.accounts {
            let known = self.users.get(&account.id);
            if known.is_none_or(MinecraftAccount::needs_sign_in) {
                self.users.insert(account.id, account);
            }
        }
        if self.default_user.is_none() {
            self.default_user = previous.selected.or(first);
        }
    }

    async fn read(path: &Path) -> Option<Self> {
        if !path.exists() {
            return Some(Self::default());
        }

        // Older builds left the file readable by everyone
        if let Err(err) = polyio::set_owner_only(path) {
            tracing::warn!("failed to restrict the auth file to its owner: {err}");
        }

        let stored = match polyio::read(path).await {
            Ok(stored) => stored,
            Err(err) => {
                tracing::warn!("failed to read auth file: {err}");
                return None;
            }
        };
        let Some(json) = vault::open(stored) else {
            tracing::warn!("the auth file was saved by another user or PC and can't be opened");
            return None;
        };
        match serde_json::from_slice(&json) {
            Ok(store) => Some(store),
            Err(err) => {
                tracing::warn!("failed to parse auth file: {err}");
                None
            }
        }
    }

    pub async fn reload_if_changed(&mut self) {
        if !self.disk_backed {
            return;
        }
        let Ok(path) = paths::auth_file() else {
            return;
        };
        let disk_stamp = stamp(&path);
        if disk_stamp.is_none() || disk_stamp == self.disk_stamp {
            return;
        }

        tracing::debug!("auth file changed on disk, reloading");
        self.disk_stamp = disk_stamp;
        if let Some(fresh) = Self::read(&path).await {
            self.users = fresh.users;
            self.default_user = fresh.default_user;
            self.took_over_previous = fresh.took_over_previous;
            self.unreadable = false;
        } else {
            self.disk_stamp = None;
        }
    }

    #[tracing::instrument(level = "debug", skip_all)]
    pub async fn save(&mut self) -> AuthResult<()> {
        self.save_to(&paths::auth_file()?).await
    }

    async fn save_to(&mut self, path: &Path) -> AuthResult<()> {
        let copy = copy_of(path);
        if self.unreadable {
            for file in [path, &copy] {
                polyio::rename(file, file.with_extension("unreadable"))
                    .await
                    .ok();
            }
            self.unreadable = false;
        }

        self.write(path).await?;
        self.disk_stamp = stamp(path);
        if let Err(err) = self.write(&copy).await {
            tracing::warn!("failed to write the second copy of the auth file: {err}");
            // An older one could bring back an account that was removed since
            polyio::remove_file(&copy).await.ok();
        }
        Ok(())
    }

    async fn write(&self, path: &Path) -> AuthResult<()> {
        let json = serde_json::to_vec(self).map_err(|source| polyio::IOError::JsonFileWrite {
            source,
            file: path.to_path_buf(),
        })?;
        match vault::seal(&json) {
            Some(sealed) => polyio::write_json_atomic_private(path, sealed).await?,
            None => polyio::write_json_atomic_private(path, self).await?,
        }
        Ok(())
    }

    pub fn has_microsoft_account(&self) -> bool {
        self.users
            .values()
            .any(|account| account.kind == AccountKind::Microsoft)
    }

    pub fn list_accounts(&self) -> Vec<MinecraftAccount> {
        self.users.values().cloned().collect()
    }

    pub fn get_account(&self, id: Uuid) -> Option<&MinecraftAccount> {
        self.users.get(&id)
    }

    #[tracing::instrument(level = "debug", skip_all, fields(username = %account.username))]
    pub async fn commit_account(
        &mut self,
        account: MinecraftAccount,
    ) -> AuthResult<MinecraftAccount> {
        self.users.insert(account.id, account.clone());

        if self.default_user.is_none() {
            self.default_user = Some(account.id);
        }

        self.save().await?;
        tracing::debug!("committed account to credentials store");
        Ok(account)
    }

    pub fn add_offline_account(&mut self, username: String) -> AuthResult<MinecraftAccount> {
        let account = self.insert_offline_account(username)?;
        Ok(account)
    }

    #[tracing::instrument(level = "debug", skip(self), fields(username = %username))]
    pub async fn add_offline_account_and_save(
        &mut self,
        username: String,
    ) -> AuthResult<MinecraftAccount> {
        let account = self.insert_offline_account(username)?;
        self.save().await?;
        Ok(account)
    }

    fn insert_offline_account(&mut self, username: String) -> AuthResult<MinecraftAccount> {
        if !self.has_microsoft_account() {
            return Err(AuthError::OfflineRequiresMicrosoft);
        }

        validate_offline_username(&username)?;

        if self
            .users
            .values()
            .any(|u| u.username.eq_ignore_ascii_case(&username))
        {
            return Err(AuthError::DuplicateUsername { username });
        }

        let account = offline_account(username);
        self.users.insert(account.id, account.clone());
        Ok(account)
    }

    #[tracing::instrument(level = "debug", skip_all, fields(%account.id))]
    pub async fn commit_refreshed_account(&mut self, account: MinecraftAccount) -> AuthResult<()> {
        self.users.insert(account.id, account);
        self.save().await?;
        tracing::debug!("stored refreshed Microsoft account");
        Ok(())
    }

    /// Keeps the entry and its default slot so the UI can offer a sign-in for
    /// this exact account The refresh token is kept too Microsoft sometimes
    /// rejects a good one and the next renewal retries it
    #[tracing::instrument(level = "debug", skip(self), fields(%id))]
    pub async fn mark_signed_out(&mut self, id: Uuid) -> AuthResult<()> {
        let Some(account) = self.users.get_mut(&id) else {
            return Err(AuthError::AccountNotFound(id));
        };

        account.signed_out = true;
        account.access_token.clear();
        self.save().await?;
        Ok(())
    }

    /// Debug aid swaps in a token Microsoft will reject and backdates expiry so
    /// the next launch walks the real `invalid_grant` path
    #[tracing::instrument(level = "debug", skip(self), fields(%id))]
    pub async fn corrupt_refresh_token(&mut self, id: Uuid) -> AuthResult<()> {
        let Some(account) = self.users.get_mut(&id) else {
            return Err(AuthError::AccountNotFound(id));
        };

        account.refresh_token = "oneclient-debug-invalid-refresh-token".to_string();
        account.expires = chrono::DateTime::UNIX_EPOCH;
        self.save().await?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip(self), fields(%id))]
    pub async fn remove_account(&mut self, id: Uuid) -> AuthResult<Option<MinecraftAccount>> {
        let removed = self.users.remove(&id);

        if self.default_user == Some(id) {
            self.default_user = self.users.keys().copied().next();
        }

        self.save().await?;
        Ok(removed)
    }

    #[tracing::instrument(level = "debug", skip(self), fields(?id))]
    pub async fn set_default_user(&mut self, id: Option<Uuid>) -> AuthResult<()> {
        if let Some(id) = id
            && !self.users.contains_key(&id)
        {
            return Err(AuthError::AccountNotFound(id));
        }

        self.default_user = id;
        self.save().await?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all)]
    pub async fn resolve_default_id(&mut self) -> AuthResult<Option<Uuid>> {
        let id = self
            .default_user
            .or_else(|| self.users.keys().copied().next());

        let Some(id) = id else {
            return Ok(None);
        };

        if !self.users.contains_key(&id) {
            return Ok(None);
        }

        if self.default_user != Some(id) {
            self.default_user = Some(id);
            self.save().await?;
        }

        Ok(Some(id))
    }

    /// Never touches the network callers that need a usable token go through
    /// [`crate::AuthService::account_for_launch`]
    #[tracing::instrument(level = "debug", skip_all)]
    pub async fn default_account(&mut self) -> AuthResult<Option<MinecraftAccount>> {
        let Some(id) = self.resolve_default_id().await? else {
            return Ok(None);
        };
        let Some(account) = self.users.get(&id).cloned() else {
            return Ok(None);
        };

        if account.is_offline() && !self.has_microsoft_account() {
            return Err(AuthError::OfflineRequiresMicrosoft);
        }

        Ok(Some(account))
    }
}

/// A transient failure must keep the existing token discarding it because
/// Wi-Fi dropped would sign the user out of a working account
pub(crate) fn is_transient_auth_error(err: &MinecraftAuthError) -> bool {
    matches!(
        err,
        MinecraftAuthError::RequestError { source, .. }
            if source.is_connect() || source.is_timeout()
    )
}

fn copy_of(path: &Path) -> PathBuf {
    path.with_file_name(paths::AUTH_FILES[1])
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

#[cfg(test)]
mod tests {
    use polyio::testing::ScratchDir;

    use super::*;

    fn account(name: &str, refresh_token: &str) -> MinecraftAccount {
        MinecraftAccount {
            id: crate::offline::offline_uuid(name),
            username: name.to_owned(),
            access_token: "access".to_owned(),
            refresh_token: refresh_token.to_owned(),
            expires: chrono::Utc::now(),
            kind: AccountKind::Microsoft,
            signed_out: false,
        }
    }

    async fn saved(dir: &ScratchDir, names: &[&str]) -> PathBuf {
        let path = dir.path().join("auth.json");
        let mut store = CredentialsStore::default();
        for name in names {
            let account = account(name, "refresh");
            store.default_user.get_or_insert(account.id);
            store.users.insert(account.id, account);
        }
        store.save_to(&path).await.unwrap();
        path
    }

    fn names(store: &CredentialsStore) -> Vec<&str> {
        let mut names: Vec<_> = store.users.values().map(|a| a.username.as_str()).collect();
        names.sort_unstable();
        names
    }

    #[tokio::test]
    async fn a_file_that_got_damaged_signs_nobody_out() {
        let dir = ScratchDir::new("auth-copy");
        let path = saved(&dir, &["Alex", "Steve"]).await;
        std::fs::write(&path, b"").unwrap();

        let store = CredentialsStore::load_from(&path).await;
        assert_eq!(names(&store), ["Alex", "Steve"]);
        assert!(store.default_user.is_some());
    }

    #[tokio::test]
    async fn an_account_that_was_removed_does_not_come_back_from_the_copy() {
        let dir = ScratchDir::new("auth-copy-removed");
        let path = saved(&dir, &["Alex", "Steve"]).await;
        let mut store = CredentialsStore::load_from(&path).await;
        store.users.retain(|_, account| account.username != "Alex");
        store.save_to(&path).await.unwrap();
        std::fs::write(&path, b"").unwrap();

        assert_eq!(names(&CredentialsStore::load_from(&path).await), ["Steve"]);
    }

    #[tokio::test]
    async fn files_that_cannot_be_opened_are_kept_when_someone_signs_in() {
        let dir = ScratchDir::new("auth-unreadable");
        let path = saved(&dir, &["Alex"]).await;
        std::fs::write(&path, b"first").unwrap();
        std::fs::write(copy_of(&path), b"second").unwrap();

        let mut store = CredentialsStore::load_from(&path).await;
        assert!(store.users.is_empty());
        store.save_to(&path).await.unwrap();
        let kept = std::fs::read(path.with_extension("unreadable")).unwrap();
        assert_eq!(kept, b"first");
    }

    #[tokio::test]
    async fn without_a_file_nobody_is_signed_in() {
        let dir = ScratchDir::new("auth-none");
        let store = CredentialsStore::load_from(&dir.path().join("auth.json")).await;
        assert!(store.users.is_empty() && !store.unreadable);
    }

    #[test]
    fn taking_over_keeps_newer_sign_ins_and_the_picked_account() {
        let steve = account("Steve", "old");
        let alex = account("Alex", "old");
        let previous = || Previous {
            selected: Some(steve.id),
            accounts: vec![alex.clone(), steve.clone()],
        };

        let mut fresh = CredentialsStore::default();
        fresh.take_over(previous());
        assert_eq!(names(&fresh), ["Alex", "Steve"]);
        assert_eq!(fresh.default_user, Some(steve.id));
        assert!(fresh.took_over_previous);

        let mut used = CredentialsStore::default();
        let mut signed_out = account("Steve", "new");
        signed_out.signed_out = true;
        used.users.insert(signed_out.id, signed_out);
        used.users.insert(alex.id, account("Alex", "new"));
        used.default_user = Some(alex.id);
        used.take_over(previous());
        assert_eq!(used.users[&alex.id].refresh_token, "new");
        assert_eq!(used.users[&steve.id].refresh_token, "old");
        assert!(!used.users[&steve.id].needs_sign_in());
        assert_eq!(used.default_user, Some(alex.id));
    }
}
