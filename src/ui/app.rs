//! Application state (trusted owner UI).

use std::sync::Mutex;
use uuid::Uuid;

use crate::broker::Broker;
use crate::model::{FieldKind, Item};
use crate::session::{Session, SessionError};
use crate::store::{ProfileStore, StoreError};

use super::widgets::zeroize_string;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    #[default]
    Loading,
    Fatal,
    Setup,
    Unlock,
    Main,
}

pub(crate) struct ItemDraft {
    pub vault_id: Uuid,
    pub replace: Option<Uuid>,
    pub item: Item,
    pub editing_secret: Vec<Uuid>,
    pub new_custom_label: String,
    pub new_custom_kind: FieldKind,
}

pub struct App {
    pub session: Option<Session>,
    pub screen: Screen,
    pub fatal_msg: String,
    pub setup_pass: String,
    pub setup_confirm: String,
    pub unlock_pass: String,
    pub error: Option<String>,
    pub draft: Option<ItemDraft>,
    pub confirm_delete_item: Option<Uuid>,
    pub confirm_delete_vault: Option<Uuid>,
    pub new_vault_name: String,
    pub show_add_vault: bool,
    pub rename_vault_id: Option<Uuid>,
    pub rename_vault_name: String,
    pub move_item_id: Option<Uuid>,
    pub change_pass_open: bool,
    pub change_cur: String,
    pub change_new: String,
    pub change_confirm: String,
    pub list_split_width: f32,
    pub show_clients: bool,
    pub new_client_name: String,
    pub new_client_path: String,
    pub clients_error: Option<String>,
    pub last_client_secret: Option<String>,
    pub broker: Option<Broker>,
    pub broker_warning: Option<String>,
    pub focused: bool,
    /// Bumped on lock so passphrase inputs remount empty.
    pub input_epoch: u64,
}

static BOOT_STORE: Mutex<Option<Result<ProfileStore, String>>> = Mutex::new(None);

pub fn prime_boot_store() {
    match ProfileStore::open_default() {
        Ok(store) => {
            *BOOT_STORE.lock().expect("boot store lock") = Some(Ok(store));
        }
        Err(StoreError::AlreadyOpen) => {
            eprintln!("{}", StoreError::AlreadyOpen);
            std::process::exit(1);
        }
        Err(e) => {
            *BOOT_STORE.lock().expect("boot store lock") = Some(Err(e.to_string()));
        }
    }
}

fn take_boot_store() -> Result<ProfileStore, String> {
    BOOT_STORE
        .lock()
        .expect("boot store lock")
        .take()
        .unwrap_or_else(|| Err("Internal startup error".into()))
}

impl App {
    pub fn boot() -> Self {
        let mut app = Self::empty();
        match take_boot_store() {
            Ok(store) => {
                let session = Session::bootstrap(store);
                match session.has_profile() {
                    Ok(true) => app.screen = Screen::Unlock,
                    Ok(false) => app.screen = Screen::Setup,
                    Err(e) => {
                        app.screen = Screen::Fatal;
                        app.fatal_msg = e.to_string();
                    }
                }
                match Broker::start(&session.store, session.clients.clone()) {
                    Ok(b) => app.broker = Some(b),
                    Err(e) => app.broker_warning = Some(format!("Broker offline: {e}")),
                }
                app.session = Some(session);
            }
            Err(msg) => {
                app.screen = Screen::Fatal;
                app.fatal_msg = msg;
            }
        }
        app.focused = true;
        app
    }

    fn empty() -> Self {
        Self {
            session: None,
            screen: Screen::Loading,
            fatal_msg: String::new(),
            setup_pass: String::new(),
            setup_confirm: String::new(),
            unlock_pass: String::new(),
            error: None,
            draft: None,
            confirm_delete_item: None,
            confirm_delete_vault: None,
            new_vault_name: String::new(),
            show_add_vault: false,
            rename_vault_id: None,
            rename_vault_name: String::new(),
            move_item_id: None,
            change_pass_open: false,
            change_cur: String::new(),
            change_new: String::new(),
            change_confirm: String::new(),
            list_split_width: 280.0,
            show_clients: false,
            new_client_name: String::new(),
            new_client_path: String::new(),
            clients_error: None,
            last_client_secret: None,
            broker: None,
            broker_warning: None,
            focused: true,
            input_epoch: 0,
        }
    }

    pub fn note_activity(&mut self) {
        let clocks = crate::session::Clocks::now();
        if let Some(session) = self.session.as_mut() {
            session.note_input(clocks);
        }
    }

    pub fn tick_policy(&mut self) -> bool {
        let clocks = crate::session::Clocks::now();
        let mut locked = false;
        if let Some(session) = self.session.as_mut() {
            let was_unlocked = session.unlocked.is_some();
            if session.tick_lock_policy(clocks, self.focused) && was_unlocked {
                locked = true;
            }
        }
        if !self.focused && !matches!(self.screen, Screen::Main) {
            zeroize_string(&mut self.setup_pass);
            zeroize_string(&mut self.setup_confirm);
            zeroize_string(&mut self.unlock_pass);
        }
        if locked {
            self.on_locked();
            if matches!(self.screen, Screen::Main) {
                self.screen = Screen::Unlock;
            }
        }
        locked
    }

    pub fn on_locked(&mut self) {
        self.clear_sensitive_inputs();
        self.input_epoch = self.input_epoch.saturating_add(1);
    }

    pub fn dismiss_client_secret(&mut self) {
        if let Some(mut secret) = self.last_client_secret.take() {
            zeroize_string(&mut secret);
        }
    }

    pub fn clear_sensitive_inputs(&mut self) {
        zeroize_string(&mut self.setup_pass);
        zeroize_string(&mut self.setup_confirm);
        zeroize_string(&mut self.unlock_pass);
        zeroize_string(&mut self.change_cur);
        zeroize_string(&mut self.change_new);
        zeroize_string(&mut self.change_confirm);
        self.dismiss_client_secret();
        self.draft = None;
        self.change_pass_open = false;
        self.broker_on_lock();
    }

    pub fn broker_on_lock(&self) {
        if let Some(b) = &self.broker {
            b.lock_down();
        }
    }

    pub fn broker_on_unlock(&self) {
        let Some(b) = &self.broker else { return };
        let Some(s) = &self.session else { return };
        let Some(u) = &s.unlocked else { return };
        b.set_clients(s.clients.clone());
        b.set_unlocked_profile(u.profile.clone());
    }

    pub fn broker_refresh_profile(&self) {
        let Some(b) = &self.broker else { return };
        let Some(s) = &self.session else { return };
        let Some(u) = &s.unlocked else { return };
        b.refresh_profile(u.profile.clone());
        b.set_clients(s.clients.clone());
    }

    pub fn map_err(err: SessionError) -> String {
        match err {
            SessionError::Crypto(crate::crypto::CryptoError::UnlockFailed) => {
                "Wrong passphrase".into()
            }
            SessionError::Store(StoreError::AlreadyOpen) => StoreError::AlreadyOpen.to_string(),
            other => other.to_string(),
        }
    }

    pub fn handle_focus(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.tick_policy();
            self.remount_auth_inputs_on_blur();
        }
    }

    /// Drop iced `text_input` widget caches for passphrase fields when the window blurs.
    fn remount_auth_inputs_on_blur(&mut self) {
        match self.screen {
            Screen::Setup => {
                zeroize_string(&mut self.setup_pass);
                zeroize_string(&mut self.setup_confirm);
                self.input_epoch = self.input_epoch.saturating_add(1);
            }
            Screen::Unlock => {
                zeroize_string(&mut self.unlock_pass);
                self.input_epoch = self.input_epoch.saturating_add(1);
            }
            Screen::Main if self.change_pass_open => {
                zeroize_string(&mut self.change_cur);
                zeroize_string(&mut self.change_new);
                zeroize_string(&mut self.change_confirm);
                self.input_epoch = self.input_epoch.saturating_add(1);
            }
            _ => {}
        }
    }

    pub fn next_tick_delay(&self) -> std::time::Duration {
        let clocks = crate::session::Clocks::now();
        if let Some(session) = &self.session {
            if let Some(d) = session.next_deadline(clocks) {
                return d.max(std::time::Duration::from_millis(50));
            }
        }
        std::time::Duration::from_secs(1)
    }

    pub fn broker_needs_poll(&self) -> bool {
        matches!(self.screen, Screen::Main) && self.broker.is_some()
    }
}
