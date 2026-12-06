//! Trusted owner desktop UI. No agent surfaces.

mod auth;
mod approvals;
mod clients_panel;
mod dialogs;
mod editor;
mod item_view;
mod main_view;
mod widgets;

use eframe::egui::{self, Ui};
use uuid::Uuid;

use std::sync::Mutex;

use crate::broker::Broker;
use crate::model::{FieldKind, Item};
use crate::session::{Clocks, Session, SessionError};
use crate::store::{ProfileStore, StoreError};
use crate::theme;

use widgets::zeroize_string;

#[derive(Default)]
pub(crate) enum Screen {
    #[default]
    Loading,
    Fatal(String),
    Setup,
    Unlock,
    Main,
}

pub(crate) struct ItemDraft {
    pub(crate) vault_id: Uuid,
    pub(crate) replace: Option<Uuid>,
    pub(crate) item: Item,
    pub(crate) editing_secret: Vec<Uuid>,
    pub(crate) new_custom_label: String,
    pub(crate) new_custom_kind: FieldKind,
}

/// Store opened once before the window so a second instance can exit without a frame.
static BOOT_STORE: Mutex<Option<Result<ProfileStore, String>>> = Mutex::new(None);

fn take_boot_store() -> Result<ProfileStore, String> {
    BOOT_STORE
        .lock()
        .expect("boot store lock")
        .take()
        .unwrap_or_else(|| Err("Internal startup error".into()))
}

pub struct GriphookApp {
    pub(crate) session: Option<Session>,
    pub(crate) screen: Screen,
    pub(crate) setup_pass: String,
    pub(crate) setup_confirm: String,
    pub(crate) unlock_pass: String,
    pub(crate) error: Option<String>,
    pub(crate) draft: Option<ItemDraft>,
    pub(crate) confirm_delete_item: Option<Uuid>,
    pub(crate) confirm_delete_vault: Option<Uuid>,
    pub(crate) new_vault_name: String,
    pub(crate) show_add_vault: bool,
    pub(crate) rename_vault_id: Option<Uuid>,
    pub(crate) rename_vault_name: String,
    pub(crate) move_item_id: Option<Uuid>,
    pub(crate) change_pass_open: bool,
    pub(crate) change_cur: String,
    pub(crate) change_new: String,
    pub(crate) change_confirm: String,
    /// List pane width; user-resizable splitter between list and detail.
    pub(crate) list_split_width: f32,
    pub(crate) show_clients: bool,
    pub(crate) new_client_name: String,
    pub(crate) new_client_path: String,
    pub(crate) clients_error: Option<String>,
    /// Shown once after registration (HMAC client secret).
    pub(crate) last_client_secret: Option<String>,
    pub(crate) broker: Option<Broker>,
    pub(crate) broker_warning: Option<String>,
}

impl GriphookApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let mut app = Self {
            session: None,
            screen: Screen::Loading,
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
        };
        match take_boot_store() {
            Ok(store) => {
                let session = Session::bootstrap(store);
                match session.has_profile() {
                    Ok(true) => app.screen = Screen::Unlock,
                    Ok(false) => app.screen = Screen::Setup,
                    Err(e) => app.screen = Screen::Fatal(e.to_string()),
                }
                match Broker::start(&session.store, session.clients.clone()) {
                    Ok(b) => app.broker = Some(b),
                    Err(e) => {
                        app.broker_warning = Some(format!("Broker offline: {e}"));
                    }
                }
                app.session = Some(session);
            }
            Err(msg) => {
                app.screen = Screen::Fatal(msg);
            }
        }
        app
    }

    pub(crate) fn clear_sensitive_inputs(&mut self) {
        zeroize_string(&mut self.setup_pass);
        zeroize_string(&mut self.setup_confirm);
        zeroize_string(&mut self.unlock_pass);
        zeroize_string(&mut self.change_cur);
        zeroize_string(&mut self.change_new);
        zeroize_string(&mut self.change_confirm);
        self.draft = None;
        self.change_pass_open = false;
        self.broker_on_lock();
    }

    pub(crate) fn broker_on_lock(&mut self) {
        if let Some(b) = &self.broker {
            b.lock_down();
        }
    }

    pub(crate) fn broker_on_unlock(&mut self) {
        let Some(b) = &self.broker else { return };
        let Some(s) = &self.session else { return };
        let Some(u) = &s.unlocked else { return };
        b.set_clients(s.clients.clone());
        b.set_unlocked_profile(u.profile.clone());
    }

    pub(crate) fn broker_refresh_profile(&mut self) {
        let Some(b) = &self.broker else { return };
        let Some(s) = &self.session else { return };
        let Some(u) = &s.unlocked else { return };
        b.refresh_profile(u.profile.clone());
        b.set_clients(s.clients.clone());
    }

    pub(crate) fn clear_widget_memory(ctx: &egui::Context) {
        ctx.memory_mut(|m| *m = egui::Memory::default());
    }

    pub(crate) fn map_err(err: SessionError) -> String {
        match err {
            SessionError::Crypto(crate::crypto::CryptoError::UnlockFailed) => {
                "Wrong passphrase".into()
            }
            SessionError::Store(StoreError::AlreadyOpen) => StoreError::AlreadyOpen.to_string(),
            other => other.to_string(),
        }
    }
}

impl eframe::App for GriphookApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let clocks = Clocks::now();
        let focused = ctx.input(|i| i.focused);
        let activity = ctx.input(|i| {
            i.pointer.any_pressed()
                || i.pointer.any_released()
                || i.smooth_scroll_delta != egui::Vec2::ZERO
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { .. }
                            | egui::Event::Text(_)
                            | egui::Event::PointerButton { .. }
                            | egui::Event::MouseWheel { .. }
                    )
                })
        });

        let mut locked_now = false;
        let mut deadline = None;
        if let Some(session) = &mut self.session {
            if activity {
                session.note_input(clocks);
            }
            let was_unlocked = session.unlocked.is_some();
            session.tick_lock_policy(clocks, focused);
            if was_unlocked && session.unlocked.is_none() {
                locked_now = true;
            }
            if !focused && !matches!(self.screen, Screen::Main) {
                zeroize_string(&mut self.setup_pass);
                zeroize_string(&mut self.setup_confirm);
                zeroize_string(&mut self.unlock_pass);
            }
            deadline = session.next_deadline(clocks);
        }
        if locked_now {
            self.clear_sensitive_inputs();
            Self::clear_widget_memory(ctx);
            if matches!(self.screen, Screen::Main) {
                self.screen = Screen::Unlock;
            }
        }
        if let Some(d) = deadline {
            ctx.request_repaint_after(d);
        }
        // Poll broker approvals while unlocked.
        if matches!(self.screen, Screen::Main) && self.broker.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let clocks = Clocks::now();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| match &self.screen {
                Screen::Loading => {
                    theme::auth_shell(ui, |ui| {
                        ui.label(theme::title("Griphook"));
                        ui.label(theme::meta("Starting…"));
                    });
                }
                Screen::Fatal(msg) => {
                    let msg = msg.clone();
                    theme::auth_shell(ui, |ui| {
                        ui.label(theme::title("Griphook"));
                        ui.add_space(8.0);
                        ui.label(theme::error_text(msg));
                    });
                }
                Screen::Setup => self.ui_setup(ui),
                Screen::Unlock => self.ui_unlock(ui),
                Screen::Main => self.ui_main(ui, clocks),
            });
    }
}

pub fn run() -> eframe::Result {
    // Single-instance lock before any window (plan §1 / verification §3).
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

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([900.0, 560.0])
            .with_title("Griphook"),
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native(
        "Griphook",
        options,
        Box::new(|cc| Ok(Box::new(GriphookApp::new(cc)))),
    )
}
