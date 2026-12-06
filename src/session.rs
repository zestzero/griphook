//! Unlocked session state, lock timers, and passphrase changes.

use std::time::{Duration, Instant, SystemTime};

use uuid::Uuid;
use zeroize::Zeroizing;

use crate::clients::{ClientRegistry, ClientsError};
use crate::crypto::{self, CryptoError, Key, Salt};
use crate::model::{
    self, blank_item, Category, FieldKind, Inverse, Item, ModelError, Profile, SearchHit,
};
use crate::store::{ProfileStore, StoreError};

pub const IDLE_LOCK: Duration = Duration::from_secs(5 * 60);
pub const REVEAL_TTL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    Store(StoreError),
    Crypto(CryptoError),
    Model(ModelError),
    Clients(ClientsError),
    Locked,
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(e) => e.fmt(f),
            Self::Crypto(e) => e.fmt(f),
            Self::Model(e) => e.fmt(f),
            Self::Clients(e) => e.fmt(f),
            Self::Locked => f.write_str("Vault is locked"),
        }
    }
}

impl std::error::Error for SessionError {}

impl From<StoreError> for SessionError {
    fn from(value: StoreError) -> Self {
        Self::Store(value)
    }
}

impl From<CryptoError> for SessionError {
    fn from(value: CryptoError) -> Self {
        Self::Crypto(value)
    }
}

impl From<ModelError> for SessionError {
    fn from(value: ModelError) -> Self {
        Self::Model(value)
    }
}

impl From<ClientsError> for SessionError {
    fn from(value: ClientsError) -> Self {
        Self::Clients(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clocks {
    pub mono: Instant,
    pub wall: SystemTime,
}

impl Clocks {
    pub fn now() -> Self {
        Self {
            mono: Instant::now(),
            wall: SystemTime::now(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevealState {
    pub item_id: Uuid,
    pub field_id: Uuid,
    pub started_mono: Instant,
    pub started_wall: SystemTime,
}

pub struct Unlocked {
    pub key: Key,
    pub salt: Salt,
    pub profile: Profile,
}

pub struct Session {
    pub store: ProfileStore,
    pub unlocked: Option<Unlocked>,
    pub selected_vault: Option<Uuid>,
    /// None = all categories.
    pub selected_category: Option<Category>,
    pub selected_item: Option<Uuid>,
    pub query: String,
    pub last_input_mono: Instant,
    pub last_input_wall: SystemTime,
    pub reveal: Option<RevealState>,
    pub status: Option<String>,
    pub durability_warning: bool,
    /// Broker client registrations (persisted; not secrets).
    pub clients: ClientRegistry,
}

impl Session {
    pub fn bootstrap(store: ProfileStore) -> Self {
        let now = Clocks::now();
        let clients = ClientRegistry::load(&store).unwrap_or_default();
        Self {
            store,
            unlocked: None,
            selected_vault: None,
            selected_category: None,
            selected_item: None,
            query: String::new(),
            last_input_mono: now.mono,
            last_input_wall: now.wall,
            reveal: None,
            status: None,
            durability_warning: false,
            clients,
        }
    }

    pub fn has_profile(&self) -> Result<bool, SessionError> {
        Ok(self.store.has_profile()?)
    }

    pub fn note_input(&mut self, clocks: Clocks) {
        self.last_input_mono = clocks.mono;
        self.last_input_wall = clocks.wall;
    }

    pub fn lock(&mut self) {
        self.unlocked = None;
        self.selected_vault = None;
        self.selected_category = None;
        self.selected_item = None;
        self.query.clear();
        self.reveal = None;
        self.status = None;
        self.durability_warning = false;
    }

    fn idle_expired(&self, clocks: Clocks) -> bool {
        let mono = clocks
            .mono
            .checked_duration_since(self.last_input_mono)
            .unwrap_or(IDLE_LOCK);
        let wall = clocks
            .wall
            .duration_since(self.last_input_wall)
            .unwrap_or(IDLE_LOCK);
        mono >= IDLE_LOCK || wall >= IDLE_LOCK
    }

    pub fn tick_lock_policy(&mut self, clocks: Clocks, focused: bool) -> bool {
        let mut locked = false;
        if self.unlocked.is_some() {
            if !focused || self.idle_expired(clocks) {
                self.lock();
                locked = true;
            }
        } else if !focused {
            // Clear pending setup/unlock inputs is UI responsibility; session has none.
        }
        if let Some(r) = &self.reveal {
            let mono = clocks
                .mono
                .checked_duration_since(r.started_mono)
                .unwrap_or(REVEAL_TTL);
            let wall = clocks
                .wall
                .duration_since(r.started_wall)
                .unwrap_or(REVEAL_TTL);
            if mono >= REVEAL_TTL || wall >= REVEAL_TTL || !focused {
                self.reveal = None;
            }
        }
        locked
    }

    pub fn next_deadline(&self, clocks: Clocks) -> Option<Duration> {
        let mut deadlines = Vec::new();
        if self.unlocked.is_some() {
            let mono_left = IDLE_LOCK.saturating_sub(
                clocks
                    .mono
                    .checked_duration_since(self.last_input_mono)
                    .unwrap_or_default(),
            );
            deadlines.push(mono_left);
        }
        if let Some(r) = &self.reveal {
            let left = REVEAL_TTL.saturating_sub(
                clocks
                    .mono
                    .checked_duration_since(r.started_mono)
                    .unwrap_or_default(),
            );
            deadlines.push(left);
        }
        deadlines.into_iter().min()
    }

    pub fn create_profile(
        &mut self,
        passphrase: &[u8],
        confirm: &[u8],
    ) -> Result<(), SessionError> {
        if self.store.has_profile()? {
            return Err(SessionError::Store(StoreError::UnsafeStorage));
        }
        crypto::validate_new_passphrase(passphrase)?;
        if passphrase != confirm {
            return Err(SessionError::Crypto(CryptoError::PassphrasePolicy));
        }
        let salt = Salt(crypto::random_bytes()?);
        let key = crypto::derive_key(passphrase, &salt)?;
        let profile = Profile::new_personal()?;
        let bytes = model::seal_profile(&profile, &key, &salt)?;
        self.commit_raw(&bytes)?;
        self.unlocked = Some(Unlocked { key, salt, profile });
        self.selected_vault = self
            .unlocked
            .as_ref()
            .map(|u| u.profile.vaults[0].id);
        Ok(())
    }

    pub fn unlock(&mut self, passphrase: &[u8]) -> Result<(), SessionError> {
        let file = self.store.read_snapshot()?;
        let (key, salt, profile) = model::open_profile_crypto(&file, passphrase)?;
        self.unlocked = Some(Unlocked { key, salt, profile });
        self.selected_vault = self
            .unlocked
            .as_ref()
            .map(|u| u.profile.vaults[0].id);
        self.selected_item = None;
        self.query.clear();
        self.reveal = None;
        Ok(())
    }

    fn commit_raw(&mut self, bytes: &[u8]) -> Result<(), SessionError> {
        match self.store.commit_bytes(bytes) {
            Ok(()) => {
                self.durability_warning = false;
                Ok(())
            }
            Err(StoreError::DurabilityWarning) => {
                self.durability_warning = true;
                self.status = Some(StoreError::DurabilityWarning.to_string());
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Apply mutation with rollback on pre-rename failure.
    pub fn mutate<F>(&mut self, f: F) -> Result<(), SessionError>
    where
        F: FnOnce(&mut Profile) -> Result<Inverse, ModelError>,
    {
        let Some(unlocked) = self.unlocked.as_mut() else {
            return Err(SessionError::Locked);
        };
        let inverse = f(&mut unlocked.profile)?;
        let sealed = match model::seal_profile(&unlocked.profile, &unlocked.key, &unlocked.salt) {
            Ok(b) => b,
            Err(err) => {
                inverse.apply(&mut unlocked.profile);
                return Err(err.into());
            }
        };
        match self.store.commit_bytes(&sealed) {
            Ok(()) => {
                self.durability_warning = false;
                Ok(())
            }
            Err(StoreError::DurabilityWarning) => {
                self.durability_warning = true;
                self.status = Some(StoreError::DurabilityWarning.to_string());
                Ok(())
            }
            Err(err) => {
                if let Some(u) = self.unlocked.as_mut() {
                    inverse.apply(&mut u.profile);
                }
                Err(err.into())
            }
        }
    }

    pub fn search(&self) -> Vec<SearchHit> {
        let Some(u) = &self.unlocked else {
            return Vec::new();
        };
        model::search_items(
            &u.profile,
            self.selected_vault,
            self.selected_category,
            &self.query,
        )
    }

    pub fn change_passphrase(
        &mut self,
        current: &[u8],
        new_pass: &[u8],
        confirm: &[u8],
    ) -> Result<(), SessionError> {
        crypto::validate_new_passphrase(new_pass)?;
        if new_pass != confirm {
            return Err(SessionError::Crypto(CryptoError::PassphrasePolicy));
        }
        let unlocked = self.unlocked.as_ref().ok_or(SessionError::Locked)?;
        let check = crypto::derive_key(current, &unlocked.salt)?;
        if !check.ct_eq(&unlocked.key) {
            return Err(SessionError::Crypto(CryptoError::UnlockFailed));
        }
        let new_salt = Salt(crypto::random_bytes()?);
        let new_key = crypto::derive_key(new_pass, &new_salt)?;
        let bytes = model::seal_profile(&unlocked.profile, &new_key, &new_salt)?;
        self.commit_raw(&bytes)?;
        // Swap only after commit, then lock
        self.lock();
        Ok(())
    }

    pub fn start_reveal(&mut self, item_id: Uuid, field_id: Uuid, clocks: Clocks) {
        self.reveal = Some(RevealState {
            item_id,
            field_id,
            started_mono: clocks.mono,
            started_wall: clocks.wall,
        });
    }

    pub fn clear_reveal(&mut self) {
        self.reveal = None;
    }

    pub fn add_vault(&mut self, name: &str) -> Result<(), SessionError> {
        self.mutate(|p| model::add_vault(p, name))
    }

    pub fn rename_vault(&mut self, id: Uuid, name: &str) -> Result<(), SessionError> {
        self.mutate(|p| model::rename_vault(p, id, name))
    }

    pub fn delete_vault(&mut self, id: Uuid) -> Result<(), SessionError> {
        self.mutate(|p| model::delete_vault(p, id))?;
        if self.selected_vault == Some(id) {
            self.selected_vault = None;
        }
        Ok(())
    }

    pub fn save_item(
        &mut self,
        vault_id: Uuid,
        item: Item,
        replace: Option<Uuid>,
    ) -> Result<(), SessionError> {
        self.mutate(|p| model::upsert_item(p, vault_id, item, replace))?;
        self.clear_reveal();
        Ok(())
    }

    pub fn delete_item(&mut self, id: Uuid) -> Result<(), SessionError> {
        self.mutate(|p| model::delete_item(p, id))?;
        if self.selected_item == Some(id) {
            self.selected_item = None;
        }
        self.clear_reveal();
        Ok(())
    }

    pub fn move_item(&mut self, id: Uuid, dest: Uuid) -> Result<(), SessionError> {
        self.mutate(|p| model::move_item(p, id, dest))?;
        self.clear_reveal();
        Ok(())
    }

    pub fn new_item_template(category: Category, title: &str) -> Result<Item, SessionError> {
        Ok(blank_item(category, title)?)
    }
}

/// Paste helper: wrap clipboard text immediately.
pub fn take_paste_text(raw: String, kind: FieldKind) -> Result<Zeroizing<String>, ModelError> {
    let z = Zeroizing::new(raw);
    model::validate_value(kind, z.as_str(), false)?;
    Ok(z)
}

#[cfg(test)]
mod vault_session_tests {
    use super::*;
    use crate::model::SecretString;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    fn temp_home() -> tempfile::TempDir {
        let t = tempfile::TempDir::new().unwrap();
        let mut perms = fs::metadata(t.path()).unwrap().permissions();
        perms.set_mode(0o700);
        fs::set_permissions(t.path(), perms).unwrap();
        t
    }

    #[test]
    fn vault_session_create_unlock_change_and_lock_timers() {
        let home = temp_home();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let mut session = Session::bootstrap(store);
        let pass = b"synthetic-test-pass";
        session.create_profile(pass, pass).unwrap();
        assert!(session.unlocked.is_some());

        let mut item = Session::new_item_template(Category::Login, "Acme").unwrap();
        item.fields[1].value = SecretString::new("pw-value".into());
        let vault = session.selected_vault.unwrap();
        let id = item.id;
        session.save_item(vault, item, None).unwrap();

        session.lock();
        assert!(session.unlocked.is_none());
        session.unlock(pass).unwrap();
        assert_eq!(session.search()[0].title, "Acme");

        // wrong passphrase
        session.lock();
        assert!(session.unlock(b"synthetic-test-nope").is_err());
        session.unlock(pass).unwrap();

        // passphrase change
        let newp = b"synthetic-test-pass2";
        session.change_passphrase(pass, newp, newp).unwrap();
        assert!(session.unlocked.is_none());
        session.unlock(newp).unwrap();
        // old fails
        session.lock();
        assert!(session.unlock(pass).is_err());
        session.unlock(newp).unwrap();

        // idle lock with synthetic clocks
        let start = Clocks::now();
        session.note_input(start);
        let later = Clocks {
            mono: start.mono + IDLE_LOCK + Duration::from_secs(1),
            wall: start.wall + IDLE_LOCK + Duration::from_secs(1),
        };
        assert!(session.tick_lock_policy(later, true));
        assert!(session.unlocked.is_none());

        session.unlock(newp).unwrap();
        session.note_input(start);
        // focus loss locks
        assert!(session.tick_lock_policy(start, false));
        assert!(session.unlocked.is_none());

        session.unlock(newp).unwrap();
        let item_id = id;
        let field_id = session.unlocked.as_ref().unwrap().profile.vaults[0].items[0].fields[1].id;
        session.start_reveal(item_id, field_id, start);
        let after_reveal = Clocks {
            mono: start.mono + REVEAL_TTL + Duration::from_millis(1),
            wall: start.wall + REVEAL_TTL + Duration::from_millis(1),
        };
        session.tick_lock_policy(after_reveal, true);
        assert!(session.reveal.is_none());

        // backward wall clock still locks via mono
        session.note_input(start);
        let back = Clocks {
            mono: start.mono + IDLE_LOCK + Duration::from_secs(1),
            wall: start.wall - Duration::from_secs(30),
        };
        assert!(session.tick_lock_policy(back, true));
    }

    #[test]
    fn vault_mutate_rolls_back_on_pre_rename_failure() {
        let home = temp_home();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let mut session = Session::bootstrap(store);
        let pass = b"synthetic-test-pass";
        session.create_profile(pass, pass).unwrap();
        let vault = session.selected_vault.unwrap();
        let mut item = Session::new_item_template(Category::SecureNote, "Keep").unwrap();
        item.fields[0].value = SecretString::new("stable".into());
        session.save_item(vault, item, None).unwrap();

        session.store.fail_before_rename = true;
        let mut item2 = Session::new_item_template(Category::SecureNote, "Temp").unwrap();
        item2.fields[0].value = SecretString::new("gone".into());
        assert!(session.save_item(vault, item2, None).is_err());
        session.store.fail_before_rename = false;
        let titles: Vec<_> = session
            .unlocked
            .as_ref()
            .unwrap()
            .profile
            .vaults[0]
            .items
            .iter()
            .map(|i| i.title.as_str())
            .collect();
        assert_eq!(titles, vec!["Keep"]);
        session.lock();
        session.unlock(pass).unwrap();
        assert_eq!(
            session.unlocked.as_ref().unwrap().profile.vaults[0].items.len(),
            1
        );
    }
}
