//! Trusted owner desktop UI. No agent surfaces.

use eframe::egui::{self, TextEdit, Ui};
use uuid::Uuid;

use crate::broker::{Broker, Decision};
use crate::clients::field_ref;
use crate::model::{
    ensure_custom_field, remove_custom_field, Category, FieldKind, Item, SecretString,
};
use crate::session::{take_paste_text, Clocks, Session, SessionError};
use crate::store::{ProfileStore, StoreError};
use crate::theme;

#[derive(Default)]
enum Screen {
    #[default]
    Loading,
    Fatal(String),
    Setup,
    Unlock,
    Main,
}

struct ItemDraft {
    vault_id: Uuid,
    replace: Option<Uuid>,
    item: Item,
    editing_secret: Vec<Uuid>,
    new_custom_label: String,
    new_custom_kind: FieldKind,
}

pub struct GriphookApp {
    session: Option<Session>,
    screen: Screen,
    setup_pass: String,
    setup_confirm: String,
    unlock_pass: String,
    error: Option<String>,
    draft: Option<ItemDraft>,
    confirm_delete_item: Option<Uuid>,
    confirm_delete_vault: Option<Uuid>,
    new_vault_name: String,
    show_add_vault: bool,
    rename_vault_id: Option<Uuid>,
    rename_vault_name: String,
    move_item_id: Option<Uuid>,
    change_pass_open: bool,
    change_cur: String,
    change_new: String,
    change_confirm: String,
    new_item_category: Category,
    new_item_title: String,
    /// List pane width; user-resizable splitter.
    list_split_width: f32,
    show_clients: bool,
    new_client_name: String,
    new_client_path: String,
    clients_error: Option<String>,
    broker: Option<Broker>,
    broker_warning: Option<String>,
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
            new_item_category: Category::Login,
            new_item_title: String::new(),
            list_split_width: 320.0,
            show_clients: false,
            new_client_name: String::new(),
            new_client_path: String::new(),
            clients_error: None,
            broker: None,
            broker_warning: None,
        };
        match ProfileStore::open_default() {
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
            Err(StoreError::AlreadyOpen) => {
                app.screen = Screen::Fatal(StoreError::AlreadyOpen.to_string());
            }
            Err(e) => app.screen = Screen::Fatal(e.to_string()),
        }
        app
    }

    fn clear_sensitive_inputs(&mut self) {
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

    fn broker_on_lock(&mut self) {
        if let Some(b) = &self.broker {
            b.lock_down();
        }
    }

    fn broker_on_unlock(&mut self) {
        let Some(b) = &self.broker else { return };
        let Some(s) = &self.session else { return };
        let Some(u) = &s.unlocked else { return };
        b.set_clients(s.clients.clone());
        b.set_unlocked_profile(u.profile.clone());
    }

    fn broker_refresh_profile(&mut self) {
        let Some(b) = &self.broker else { return };
        let Some(s) = &self.session else { return };
        let Some(u) = &s.unlocked else { return };
        b.refresh_profile(u.profile.clone());
        b.set_clients(s.clients.clone());
    }

    fn clear_widget_memory(ctx: &egui::Context) {
        ctx.memory_mut(|m| *m = egui::Memory::default());
    }

    fn map_err(err: SessionError) -> String {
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

impl GriphookApp {
    fn ui_setup(&mut self, ui: &mut Ui) {
        theme::auth_shell(ui, |ui| {
            ui.label(theme::title("Create profile"));
            ui.add_space(6.0);
            ui.label(theme::meta(
                "Encrypted credentials for this macOS account only. Run untrusted AI agents under a separate standard user (or VM). App lock does not protect a same-user agent.",
            ));
            ui.add_space(10.0);
            ui.label(theme::body(
                "Long random passphrase (15–1024 bytes). There is no recovery.",
            ));
            ui.add_space(12.0);
            ui.label(theme::meta("Passphrase"));
            password_edit(ui, "setup_pass", &mut self.setup_pass);
            ui.add_space(8.0);
            ui.label(theme::meta("Confirm"));
            password_edit(ui, "setup_confirm", &mut self.setup_confirm);
            if let Some(err) = &self.error {
                ui.add_space(8.0);
                ui.label(theme::error_text(err.clone()));
            }
            ui.add_space(14.0);
            if theme::primary_button(ui, "Create profile").clicked() {
                let pass = self.setup_pass.as_bytes().to_vec();
                let conf = self.setup_confirm.as_bytes().to_vec();
                if let Some(session) = &mut self.session {
                    match session.create_profile(&pass, &conf) {
                        Ok(()) => {
                            zeroize_string(&mut self.setup_pass);
                            zeroize_string(&mut self.setup_confirm);
                            self.error = None;
                            self.screen = Screen::Main;
                            self.broker_on_unlock();
                        }
                        Err(e) => self.error = Some(Self::map_err(e)),
                    }
                }
            }
        });
    }

    fn ui_unlock(&mut self, ui: &mut Ui) {
        let mut do_unlock = false;
        theme::auth_shell(ui, |ui| {
            ui.label(theme::title("Unlock"));
            ui.add_space(6.0);
            ui.label(theme::meta("Enter your profile passphrase."));
            ui.add_space(12.0);
            ui.label(theme::meta("Passphrase"));
            password_edit(ui, "unlock_pass", &mut self.unlock_pass);
            if let Some(err) = &self.error {
                ui.add_space(8.0);
                ui.label(theme::error_text(err.clone()));
            }
            ui.add_space(14.0);
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if theme::primary_button(ui, "Unlock").clicked() || enter {
                do_unlock = true;
            }
        });
        if do_unlock {
            let pass = self.unlock_pass.as_bytes().to_vec();
            if let Some(session) = &mut self.session {
                match session.unlock(&pass) {
                    Ok(()) => {
                        zeroize_string(&mut self.unlock_pass);
                        self.error = None;
                        self.screen = Screen::Main;
                        self.broker_on_unlock();
                    }
                    Err(e) => self.error = Some(Self::map_err(e)),
                }
            }
        }
    }

    fn ui_main(&mut self, ui: &mut Ui, clocks: Clocks) {
        if self.session.as_ref().is_none_or(|s| s.unlocked.is_none()) {
            if self.session.is_some() {
                self.screen = Screen::Unlock;
            }
            return;
        }

        if self.change_pass_open {
            theme::page_frame().show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    theme::auth_card_frame().show(ui, |ui| {
                        ui.set_width(420.0);
                        self.ui_change_pass(ui);
                    });
                });
            });
            return;
        }

        let profile_vaults: Vec<(Uuid, String, usize)> = self
            .session
            .as_ref()
            .and_then(|s| s.unlocked.as_ref())
            .map(|u| {
                u.profile
                    .vaults
                    .iter()
                    .map(|v| (v.id, v.name.clone(), v.items.len()))
                    .collect()
            })
            .unwrap_or_default();
        let selected_vault = self.session.as_ref().and_then(|s| s.selected_vault);
        let selected_item = self.session.as_ref().and_then(|s| s.selected_item);
        let hits = self.session.as_ref().map(|s| s.search()).unwrap_or_default();
        let status = self.session.as_ref().and_then(|s| s.status.clone());

        enum Action {
            SelectAllVaults,
            SelectVault(Uuid),
            AddVault(String),
            BeginRename(Uuid, String),
            ConfirmDeleteVault(Uuid),
            SetQuery(String),
            NewItem,
            SelectItem(Uuid),
            Lock,
            OpenChangePass,
            ToggleAddVault,
            OpenClients,
        }
        let mut actions = Vec::new();
        let mut query = self
            .session
            .as_ref()
            .map(|s| s.query.clone())
            .unwrap_or_default();

        theme::page_frame().show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.vertical(|ui| {
                // —— Top bar ——
                theme::top_bar_frame().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("Griphook")
                                .size(16.0)
                                .strong()
                                .color(theme::INK),
                        );
                        ui.add_space(8.0);
                        if theme::tab_chip(ui, "All vaults", selected_vault.is_none()).clicked() {
                            actions.push(Action::SelectAllVaults);
                        }
                        for (id, name, _) in &profile_vaults {
                            if theme::tab_chip(ui, name, selected_vault == Some(*id)).clicked() {
                                actions.push(Action::SelectVault(*id));
                            }
                        }
                        if theme::ghost_button(ui, "+ Vault").clicked() {
                            actions.push(Action::ToggleAddVault);
                        }
                        if let Some(vid) = selected_vault {
                            if theme::ghost_button(ui, "Rename").clicked() {
                                let name = profile_vaults
                                    .iter()
                                    .find(|(id, _, _)| *id == vid)
                                    .map(|(_, n, _)| n.clone())
                                    .unwrap_or_default();
                                actions.push(Action::BeginRename(vid, name));
                            }
                            if theme::ghost_button(ui, "Delete vault").clicked() {
                                actions.push(Action::ConfirmDeleteVault(vid));
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::secondary_button(ui, "Lock").clicked() {
                                actions.push(Action::Lock);
                            }
                            if theme::ghost_button(ui, "Clients").clicked() {
                                actions.push(Action::OpenClients);
                            }
                            if theme::ghost_button(ui, "Passphrase").clicked() {
                                actions.push(Action::OpenChangePass);
                            }
                            let te = ui.add(
                                TextEdit::singleline(&mut query)
                                    .hint_text("Search titles…")
                                    .desired_width(160.0),
                            );
                            if te.changed() {
                                actions.push(Action::SetQuery(query.clone()));
                            }
                        });
                    });
                    if self.show_add_vault {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                TextEdit::singleline(&mut self.new_vault_name)
                                    .hint_text("New vault name")
                                    .desired_width(200.0),
                            );
                            if theme::primary_button(ui, "Add").clicked() {
                                actions.push(Action::AddVault(self.new_vault_name.clone()));
                            }
                            if theme::ghost_button(ui, "Cancel").clicked() {
                                actions.push(Action::ToggleAddVault);
                            }
                        });
                    }
                    if let Some(status) = &status {
                        ui.add_space(4.0);
                        ui.label(theme::warn_text(status.clone()));
                    }
                    if let Some(err) = &self.error {
                        ui.add_space(4.0);
                        ui.label(theme::error_text(err.clone()));
                    }
                });

                // —— Split (resizable) ——
                ui.horizontal_top(|ui| {
                    let total_w = ui.available_width();
                    let splitter_w = theme::SPLITTER_HIT;
                    let min_list = 220.0;
                    let min_detail = 280.0;
                    let max_list = (total_w - splitter_w - min_detail).max(min_list);
                    self.list_split_width = self.list_split_width.clamp(min_list, max_list);
                    let list_w = self.list_split_width;

                    theme::list_pane_frame().show(ui, |ui| {
                        ui.set_width(list_w);
                        ui.set_min_height(ui.available_height());
                        // Parent is horizontal_top; force column layout for the list pane.
                        ui.vertical(|ui| {
                            ui.label(theme::meta(format!("{} items", hits.len())));
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("new_cat")
                                    .selected_text(self.new_item_category.label())
                                    .show_ui(ui, |ui| {
                                        for c in Category::all() {
                                            ui.selectable_value(
                                                &mut self.new_item_category,
                                                c,
                                                c.label(),
                                            );
                                        }
                                    });
                                let title_w = (ui.available_width() - 72.0).max(80.0);
                                ui.add(
                                    TextEdit::singleline(&mut self.new_item_title)
                                        .hint_text("Title")
                                        .desired_width(title_w),
                                );
                                if theme::primary_button(ui, "New").clicked() {
                                    actions.push(Action::NewItem);
                                }
                            });
                            ui.add_space(10.0);
                            egui::ScrollArea::vertical()
                                .id_salt("item_list")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if hits.is_empty() {
                                        ui.label(theme::body("No items"));
                                        ui.label(theme::meta(
                                            "Create one above, or pick another vault tab.",
                                        ));
                                    } else {
                                        for h in &hits {
                                            let selected = selected_item == Some(h.item_id);
                                            let subtitle = format!(
                                                "{} · {} · {}",
                                                h.category.label(),
                                                h.vault_name,
                                                h.short_id
                                            );
                                            if theme::list_row(ui, selected, &h.title, &subtitle)
                                                .clicked()
                                            {
                                                actions.push(Action::SelectItem(h.item_id));
                                            }
                                            ui.add_space(6.0);
                                        }
                                    }
                                });
                        });
                    });

                    theme::v_splitter(
                        ui,
                        &mut self.list_split_width,
                        min_list,
                        max_list,
                    );

                    let detail_w = (total_w - self.list_split_width - splitter_w).max(min_detail);
                    theme::detail_pane_frame().show(ui, |ui| {
                        ui.set_width(detail_w);
                        ui.set_min_height(ui.available_height());
                        // Parent is horizontal_top; force column layout for the detail pane.
                        ui.vertical(|ui| {
                            if self.draft.is_some() {
                                self.ui_editor(ui, clocks);
                            } else if let Some(item_id) =
                                self.session.as_ref().and_then(|s| s.selected_item)
                            {
                                self.ui_item_view(ui, item_id, clocks);
                            } else {
                                ui.add_space(24.0);
                                ui.label(theme::section("Select an item"));
                                ui.label(theme::meta(
                                    "Choose a row on the left. Secrets stay masked until Reveal.",
                                ));
                            }
                        });
                    });
                });
            });
        });

        for action in actions {
            match action {
                Action::SelectAllVaults => {
                    if let Some(s) = self.session.as_mut() {
                        s.selected_vault = None;
                        s.clear_reveal();
                    }
                }
                Action::SelectVault(id) => {
                    if let Some(s) = self.session.as_mut() {
                        s.selected_vault = Some(id);
                        s.clear_reveal();
                    }
                }
                Action::AddVault(name) => {
                    if let Some(s) = self.session.as_mut() {
                        match s.add_vault(&name) {
                            Ok(()) => {
                                self.new_vault_name.clear();
                                self.show_add_vault = false;
                                self.error = None;
                            }
                            Err(e) => self.error = Some(Self::map_err(e)),
                        }
                    }
                }
                Action::BeginRename(vid, name) => {
                    self.rename_vault_id = Some(vid);
                    self.rename_vault_name = name;
                }
                Action::ConfirmDeleteVault(vid) => {
                    self.confirm_delete_vault = Some(vid);
                }
                Action::SetQuery(q) => {
                    if let Some(s) = self.session.as_mut() {
                        s.query = q;
                    }
                }
                Action::NewItem => {
                    let title = if self.new_item_title.trim().is_empty() {
                        "Untitled".to_string()
                    } else {
                        self.new_item_title.clone()
                    };
                    let category = self.new_item_category;
                    let vault_id = match selected_vault {
                        Some(v) => Some(v),
                        None if profile_vaults.len() == 1 => Some(profile_vaults[0].0),
                        None => {
                            self.error =
                                Some("Select a vault tab before creating an item".into());
                            None
                        }
                    };
                    if let Some(vault_id) = vault_id {
                        match Session::new_item_template(category, &title) {
                            Ok(item) => {
                                self.draft = Some(ItemDraft {
                                    vault_id,
                                    replace: None,
                                    item,
                                    editing_secret: Vec::new(),
                                    new_custom_label: String::new(),
                                    new_custom_kind: FieldKind::Text,
                                });
                                self.new_item_title.clear();
                                if let Some(s) = self.session.as_mut() {
                                    s.clear_reveal();
                                }
                            }
                            Err(e) => self.error = Some(Self::map_err(e)),
                        }
                    }
                }
                Action::SelectItem(id) => {
                    if let Some(s) = self.session.as_mut() {
                        s.selected_item = Some(id);
                        s.clear_reveal();
                    }
                    self.draft = None;
                }
                Action::Lock => {
                    if let Some(session) = self.session.as_mut() {
                        session.lock();
                    }
                    self.clear_sensitive_inputs();
                    Self::clear_widget_memory(ui.ctx());
                    self.screen = Screen::Unlock;
                    return;
                }
                Action::OpenChangePass => {
                    self.change_pass_open = true;
                }
                Action::ToggleAddVault => {
                    self.show_add_vault = !self.show_add_vault;
                    if !self.show_add_vault {
                        self.new_vault_name.clear();
                    }
                }
                Action::OpenClients => {
                    self.show_clients = true;
                    self.clients_error = None;
                }
            }
        }

        if self.show_clients {
            self.ui_clients(ui);
        }
        self.ui_approvals(ui);
        self.ui_dialogs(ui);
    }



    fn ui_approvals(&mut self, ui: &mut Ui) {
        let Some(broker) = &self.broker else { return };
        let pending = broker.pending_approvals();
        if pending.is_empty() {
            return;
        }
        let mut decisions: Vec<(uuid::Uuid, Decision)> = Vec::new();
        egui::Window::new("Broker approval")
            .collapsible(false)
            .resizable(true)
            .default_width(480.0)
            .show(ui.ctx(), |ui| {
                ui.label(theme::meta(
                    "A registered client wants to run a command with vault refs. Secrets stay in Griphook.",
                ));
                if let Some(w) = &self.broker_warning {
                    ui.label(theme::warn_text(w.clone()));
                }
                for p in &pending {
                    theme::nested_frame().show(ui, |ui| {
                        ui.label(theme::section(format!("Client: {}", p.client_name)));
                        ui.label(theme::meta(format!("cwd {}", p.cwd)));
                        ui.label(theme::meta(format!("cmd {}", p.command.join(" "))));
                        for b in &p.bindings {
                            ui.label(theme::meta(format!(
                                "{} ← {} / {} ({})",
                                b.env, b.item_title, b.field_label, b.ref_str
                            )));
                        }
                        ui.horizontal(|ui| {
                            if theme::danger_button(ui, "Deny").clicked() {
                                decisions.push((p.request_id, Decision::Deny));
                            }
                            if theme::secondary_button(ui, "Once").clicked() {
                                decisions.push((p.request_id, Decision::AllowOnce));
                            }
                            if theme::ghost_button(ui, "5 min").clicked() {
                                decisions.push((
                                    p.request_id,
                                    Decision::AllowTtl(std::time::Duration::from_secs(300)),
                                ));
                            }
                            if theme::ghost_button(ui, "15 min").clicked() {
                                decisions.push((
                                    p.request_id,
                                    Decision::AllowTtl(std::time::Duration::from_secs(900)),
                                ));
                            }
                            if theme::primary_button(ui, "60 min").clicked() {
                                decisions.push((
                                    p.request_id,
                                    Decision::AllowTtl(std::time::Duration::from_secs(3600)),
                                ));
                            }
                        });
                    });
                    ui.add_space(8.0);
                }
            });
        if let Some(b) = &self.broker {
            for (id, d) in decisions {
                b.decide(id, d);
            }
        }
    }

    fn ui_clients(&mut self, ui: &mut Ui) {
        let mut close = false;
        let mut register = false;
        let mut toggle: Option<(Uuid, bool)> = None;
        let mut remove: Option<Uuid> = None;

        let clients_snapshot = self
            .session
            .as_ref()
            .map(|s| s.clients.clients.clone())
            .unwrap_or_default();

        egui::Window::new("Broker clients")
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .show(ui.ctx(), |ui| {
                ui.label(theme::meta(
                    "Register a project path so skills can request runs. Secrets never leave Griphook without approval (broker P1b+).",
                ));
                ui.add_space(8.0);
                if let Some(err) = &self.clients_error {
                    ui.label(theme::error_text(err.clone()));
                }
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.new_client_name)
                            .hint_text("Name (e.g. my-app skill)")
                            .desired_width(180.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.new_client_path)
                            .hint_text("/absolute/project/path")
                            .desired_width(260.0),
                    );
                    if theme::primary_button(ui, "Register").clicked() {
                        register = true;
                    }
                });
                ui.add_space(10.0);
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    if clients_snapshot.is_empty() {
                        ui.label(theme::body("No clients yet"));
                    }
                    for c in &clients_snapshot {
                        theme::nested_frame().show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&c.name)
                                    .strong()
                                    .color(theme::INK),
                            );
                            ui.label(theme::meta(format!("id {}", c.client_id)));
                            ui.label(theme::meta(&c.root_path));
                            ui.label(theme::meta(if c.enabled {
                                "enabled"
                            } else {
                                "disabled"
                            }));
                            ui.horizontal(|ui| {
                                let label = if c.enabled { "Disable" } else { "Enable" };
                                if theme::ghost_button(ui, label).clicked() {
                                    toggle = Some((c.client_id, !c.enabled));
                                }
                                if theme::danger_button(ui, "Remove").clicked() {
                                    remove = Some(c.client_id);
                                }
                            });
                        });
                        ui.add_space(6.0);
                    }
                });
                ui.add_space(8.0);
                if theme::secondary_button(ui, "Close").clicked() {
                    close = true;
                }
            });

        if register {
            if let Some(s) = self.session.as_mut() {
                match s.clients.register(&self.new_client_name, &self.new_client_path) {
                    Ok(id) => {
                        if let Err(e) = s.clients.save(&s.store) {
                            self.clients_error = Some(e.to_string());
                        } else {
                            self.new_client_name.clear();
                            self.new_client_path.clear();
                            self.clients_error = None;
                            s.status = Some(format!("Registered client {id}"));
                            if let Some(b) = &self.broker {
                                b.set_clients(s.clients.clone());
                            }
                        }
                    }
                    Err(e) => self.clients_error = Some(e.to_string()),
                }
            }
        }
        if let Some((id, en)) = toggle {
            if let Some(s) = self.session.as_mut() {
                if let Err(e) = s.clients.set_enabled(id, en).and_then(|_| s.clients.save(&s.store))
                {
                    self.clients_error = Some(e.to_string());
                }
            }
        }
        if let Some(id) = remove {
            if let Some(s) = self.session.as_mut() {
                if let Err(e) = s.clients.remove(id).and_then(|_| s.clients.save(&s.store)) {
                    self.clients_error = Some(e.to_string());
                }
            }
        }
        if close {
            self.show_clients = false;
            self.clients_error = None;
        }
    }

    fn ui_dialogs(&mut self, ui: &mut Ui) {
        if let Some(vid) = self.confirm_delete_vault {
            let mut close = false;
            let mut do_delete = false;
            egui::Window::new("Delete vault?")
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    ui.label(theme::body("Delete this empty vault?"));
                    ui.horizontal(|ui| {
                        if theme::danger_button(ui, "Delete").clicked() {
                            do_delete = true;
                            close = true;
                        }
                        if theme::ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            if do_delete {
                if let Some(session) = self.session.as_mut() {
                    match session.delete_vault(vid) {
                        Ok(()) => self.error = None,
                        Err(e) => self.error = Some(Self::map_err(e)),
                    }
                }
            }
            if close {
                self.confirm_delete_vault = None;
            }
        }
        if let Some(iid) = self.confirm_delete_item {
            let mut close = false;
            let mut do_delete = false;
            egui::Window::new("Delete item?")
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    ui.label(theme::body("Delete this item from the current snapshot?"));
                    ui.horizontal(|ui| {
                        if theme::danger_button(ui, "Delete").clicked() {
                            do_delete = true;
                            close = true;
                        }
                        if theme::ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            if do_delete {
                if let Some(session) = self.session.as_mut() {
                    match session.delete_item(iid) {
                        Ok(()) => {
                            self.error = None;
                            self.draft = None;
                        }
                        Err(e) => self.error = Some(Self::map_err(e)),
                    }
                }
            }
            if close {
                self.confirm_delete_item = None;
            }
        }
        if let Some(vid) = self.rename_vault_id {
            let mut close = false;
            let mut save = false;
            egui::Window::new("Rename vault")
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    ui.text_edit_singleline(&mut self.rename_vault_name);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, "Save").clicked() {
                            save = true;
                        }
                        if theme::ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            if save {
                let name = self.rename_vault_name.clone();
                if let Some(session) = self.session.as_mut() {
                    match session.rename_vault(vid, &name) {
                        Ok(()) => {
                            self.error = None;
                            close = true;
                        }
                        Err(e) => self.error = Some(Self::map_err(e)),
                    }
                }
            }
            if close {
                self.rename_vault_id = None;
            }
        }
        if let Some(iid) = self.move_item_id {
            let vaults: Vec<(Uuid, String)> = self
                .session
                .as_ref()
                .and_then(|s| s.unlocked.as_ref())
                .map(|u| {
                    u.profile
                        .vaults
                        .iter()
                        .map(|v| (v.id, v.name.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let mut close = false;
            let mut dest: Option<Uuid> = None;
            egui::Window::new("Move item")
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    ui.label(theme::body("Choose destination vault"));
                    for (vid, name) in &vaults {
                        if theme::secondary_button(ui, name).clicked() {
                            dest = Some(*vid);
                        }
                    }
                    if theme::ghost_button(ui, "Cancel").clicked() {
                        close = true;
                    }
                });
            if let Some(vid) = dest {
                if let Some(session) = self.session.as_mut() {
                    match session.move_item(iid, vid) {
                        Ok(()) => {
                            self.error = None;
                            close = true;
                        }
                        Err(e) => self.error = Some(Self::map_err(e)),
                    }
                }
            }
            if close {
                self.move_item_id = None;
            }
        }
    }

    fn ui_change_pass(&mut self, ui: &mut Ui) {
        ui.label(theme::title("Change passphrase"));
        ui.add_space(8.0);
        ui.label(theme::meta("Current"));
        password_edit(ui, "chg_cur", &mut self.change_cur);
        ui.label(theme::meta("New"));
        password_edit(ui, "chg_new", &mut self.change_new);
        ui.label(theme::meta("Confirm"));
        password_edit(ui, "chg_conf", &mut self.change_confirm);
        if let Some(err) = &self.error {
            ui.label(theme::error_text(err.clone()));
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if theme::primary_button(ui, "Save and lock").clicked() {
                let cur = self.change_cur.as_bytes().to_vec();
                let newp = self.change_new.as_bytes().to_vec();
                let conf = self.change_confirm.as_bytes().to_vec();
                if let Some(session) = self.session.as_mut() {
                    match session.change_passphrase(&cur, &newp, &conf) {
                        Ok(()) => {
                            self.clear_sensitive_inputs();
                            self.change_pass_open = false;
                            self.screen = Screen::Unlock;
                            Self::clear_widget_memory(ui.ctx());
                        }
                        Err(e) => self.error = Some(Self::map_err(e)),
                    }
                }
            }
            if theme::ghost_button(ui, "Cancel").clicked() {
                zeroize_string(&mut self.change_cur);
                zeroize_string(&mut self.change_new);
                zeroize_string(&mut self.change_confirm);
                self.change_pass_open = false;
            }
        });
    }

    fn ui_item_view(&mut self, ui: &mut Ui, item_id: Uuid, clocks: Clocks) {
        let Some((item, vault_id, vault_name)) = self.session.as_ref().and_then(|session| {
            let unlocked = session.unlocked.as_ref()?;
            let (vi, ii) = unlocked.profile.find_item(item_id).ok()?;
            Some((
                unlocked.profile.vaults[vi].items[ii].clone(),
                unlocked.profile.vaults[vi].id,
                unlocked.profile.vaults[vi].name.clone(),
            ))
        }) else {
            ui.label(theme::body("Item not found"));
            return;
        };
        let revealing_field = self.session.as_ref().and_then(|s| {
            s.reveal.as_ref().and_then(|r| {
                if r.item_id == item.id {
                    Some(r.field_id)
                } else {
                    None
                }
            })
        });

        ui.label(theme::title(item.title.clone()));
        ui.label(theme::meta(format!(
            "{} · {}",
            item.category.label(),
            vault_name
        )));

        let mut edit = false;
        let mut move_it = false;
        let mut delete_it = false;
        let mut hide = false;
        let mut reveal: Option<Uuid> = None;

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if theme::primary_button(ui, "Edit").clicked() {
                edit = true;
            }
            if theme::secondary_button(ui, "Move").clicked() {
                move_it = true;
            }
            if theme::ghost_button(ui, "Delete").clicked() {
                delete_it = true;
            }
        });
        ui.add_space(12.0);
        egui::ScrollArea::vertical().id_salt("item_view").show(ui, |ui| {
            for field in &item.fields {
                theme::nested_frame().show(ui, |ui| {
                    ui.label(egui::RichText::new(&field.label).size(12.0).color(theme::INK_MUTED));
                    if field.kind.is_concealed() {
                        let revealing = revealing_field == Some(field.id);
                        if revealing {
                            if field.kind.is_multiline() {
                                egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(field.value.as_str())
                                            .selectable(false)
                                            .wrap(),
                                    );
                                });
                            } else {
                                ui.add(egui::Label::new(field.value.as_str()).selectable(false));
                            }
                            if theme::ghost_button(ui, "Hide").clicked() {
                                hide = true;
                            }
                        } else {
                            ui.label(secret_mask());
                            if theme::ghost_button(ui, "Reveal").clicked() {
                                reveal = Some(field.id);
                            }
                        }
                    } else {
                        ui.add(egui::Label::new(field.value.as_str()).selectable(false));
                    }
                    let ref_s = field_ref(item.id, field.id);
                    ui.horizontal(|ui| {
                        ui.label(theme::meta("Ref"));
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&ref_s)
                                    .size(11.0)
                                    .color(theme::INK_MUTED)
                                    .monospace(),
                            )
                            .selectable(true),
                        );
                        if theme::ghost_button(ui, "Copy ref").clicked() {
                            if let Err(e) = copy_text_to_clipboard(&ref_s) {
                                self.error = Some(e);
                            } else if let Some(s) = self.session.as_mut() {
                                s.status = Some("Copied field ref (not a secret)".into());
                            }
                        }
                    });
                });
                ui.add_space(8.0);
            }
        });

        if edit {
            self.draft = Some(ItemDraft {
                vault_id,
                replace: Some(item.id),
                item: item.clone(),
                editing_secret: Vec::new(),
                new_custom_label: String::new(),
                new_custom_kind: FieldKind::Text,
            });
            if let Some(s) = self.session.as_mut() {
                s.clear_reveal();
            }
        }
        if move_it {
            self.move_item_id = Some(item.id);
        }
        if delete_it {
            self.confirm_delete_item = Some(item.id);
        }
        if hide {
            if let Some(s) = self.session.as_mut() {
                s.clear_reveal();
            }
        }
        if let Some(fid) = reveal {
            if let Some(s) = self.session.as_mut() {
                s.start_reveal(item.id, fid, clocks);
            }
        }
    }

    fn ui_editor(&mut self, ui: &mut Ui, clocks: Clocks) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        ui.label(theme::title(if draft.replace.is_some() {
            "Edit item"
        } else {
            "New item"
        }));
        ui.add_space(8.0);
        ui.label(theme::meta("Title"));
        ui.add(
            TextEdit::singleline(&mut draft.item.title)
                .desired_width(ui.available_width()),
        );

        let revealing_field = self.session.as_ref().and_then(|s| {
            s.reveal.as_ref().and_then(|r| {
                if r.item_id == draft.item.id {
                    Some(r.field_id)
                } else {
                    None
                }
            })
        });

        let mut start_edit: Option<Uuid> = None;
        let mut stop_edit: Option<Uuid> = None;
        let mut hide_reveal = false;
        let mut reveal_field: Option<Uuid> = None;
        let mut remove_field: Option<Uuid> = None;
        let mut paste_target: Option<usize> = None;

        ui.add_space(8.0);
        for (idx, field) in draft.item.fields.iter_mut().enumerate() {
            theme::nested_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    egui::RichText::new(&field.label)
                        .size(12.0)
                        .color(theme::INK_MUTED),
                );
                let editing = draft.editing_secret.contains(&field.id);
                if field.kind.is_concealed() && !editing {
                    let revealing = revealing_field == Some(field.id);
                    if revealing {
                        if field.kind.is_multiline() {
                            egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(field.value.as_str())
                                        .selectable(false)
                                        .wrap(),
                                );
                            });
                        } else {
                            ui.add(egui::Label::new(field.value.as_str()).selectable(false));
                        }
                        ui.horizontal(|ui| {
                            if theme::ghost_button(ui, "Hide").clicked() {
                                hide_reveal = true;
                            }
                            if theme::ghost_button(ui, "Edit value").clicked() {
                                start_edit = Some(field.id);
                            }
                        });
                    } else {
                        ui.label(secret_mask());
                        ui.horizontal(|ui| {
                            if theme::ghost_button(ui, "Reveal").clicked() {
                                reveal_field = Some(field.id);
                            }
                            if theme::ghost_button(ui, "Edit value").clicked() {
                                start_edit = Some(field.id);
                            }
                        });
                    }
                } else if field.kind.is_multiline() {
                    let mut buf = field.value.as_str().to_string();
                    let output = TextEdit::multiline(&mut buf)
                        .desired_width(ui.available_width())
                        .desired_rows(4)
                        .id_source(format!("f_{}", field.id))
                        .show(ui);
                    let mut state = output.state;
                    state.clear_undoer();
                    state.store(ui.ctx(), output.response.id);
                    field.value = SecretString::new(buf);
                    ui.horizontal(|ui| {
                        if theme::ghost_button(ui, "Paste").clicked() {
                            paste_target = Some(idx);
                        }
                        if field.kind.is_concealed()
                            && theme::ghost_button(ui, "Done editing").clicked()
                        {
                            stop_edit = Some(field.id);
                        }
                    });
                } else if field.kind.is_concealed() {
                    let mut buf = field.value.as_str().to_string();
                    password_edit(ui, format!("f_{}", field.id), &mut buf);
                    field.value = SecretString::new(buf);
                    ui.horizontal(|ui| {
                        if theme::ghost_button(ui, "Paste").clicked() {
                            paste_target = Some(idx);
                        }
                        if theme::ghost_button(ui, "Done editing").clicked() {
                            stop_edit = Some(field.id);
                        }
                    });
                } else {
                    let mut buf = field.value.as_str().to_string();
                    let output = TextEdit::singleline(&mut buf)
                        .desired_width(ui.available_width())
                        .id_source(format!("f_{}", field.id))
                        .show(ui);
                    let mut state = output.state;
                    state.clear_undoer();
                    state.store(ui.ctx(), output.response.id);
                    field.value = SecretString::new(buf);
                    if theme::ghost_button(ui, "Paste").clicked() {
                        paste_target = Some(idx);
                    }
                }
                let preset_len = match draft.item.category {
                    Category::Login => 3,
                    Category::ApiCredential | Category::SshKey => 2,
                    Category::SecureNote => 1,
                };
                if idx >= preset_len && theme::ghost_button(ui, "Remove field").clicked() {
                    remove_field = Some(field.id);
                }
            });
            ui.add_space(6.0);
        }

        if let Some(id) = start_edit {
            if let Some(d) = self.draft.as_mut() {
                d.editing_secret.push(id);
            }
            if let Some(s) = self.session.as_mut() {
                s.clear_reveal();
            }
        }
        if let Some(id) = stop_edit {
            if let Some(d) = self.draft.as_mut() {
                d.editing_secret.retain(|x| *x != id);
            }
        }
        if hide_reveal {
            if let Some(s) = self.session.as_mut() {
                s.clear_reveal();
            }
        }
        if let Some(fid) = reveal_field {
            if let Some(d) = &self.draft {
                if let Some(s) = self.session.as_mut() {
                    s.start_reveal(d.item.id, fid, clocks);
                }
            }
        }
        if let Some(fid) = remove_field {
            if let Some(d) = self.draft.as_mut() {
                let _ = remove_custom_field(&mut d.item, fid);
            }
        }
        if let Some(idx) = paste_target {
            match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                Ok(text) => {
                    if let Some(d) = self.draft.as_mut() {
                        let kind = d.item.fields[idx].kind;
                        match take_paste_text(text, kind) {
                            Ok(z) => {
                                d.item.fields[idx].value =
                                    SecretString::new(z.as_str().to_string());
                                self.error = None;
                            }
                            Err(_) => {
                                self.error = Some("Clipboard content could not be used".into());
                            }
                        }
                    }
                }
                Err(_) => {
                    self.error = Some("Clipboard content could not be used".into());
                }
            }
        }

        if let Some(draft) = self.draft.as_mut() {
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut draft.new_custom_label)
                        .hint_text("Custom field")
                        .desired_width(120.0),
                );
                egui::ComboBox::from_id_salt("custom_kind")
                    .selected_text(format!("{:?}", draft.new_custom_kind))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut draft.new_custom_kind, FieldKind::Text, "text");
                        ui.selectable_value(
                            &mut draft.new_custom_kind,
                            FieldKind::Concealed,
                            "concealed",
                        );
                        ui.selectable_value(
                            &mut draft.new_custom_kind,
                            FieldKind::MultilineConcealed,
                            "multiline_concealed",
                        );
                    });
                if theme::ghost_button(ui, "Add field").clicked() {
                    let label = draft.new_custom_label.clone();
                    let kind = draft.new_custom_kind;
                    if let Err(e) = ensure_custom_field(&mut draft.item, &label, kind) {
                        self.error = Some(e.to_string());
                    } else {
                        draft.new_custom_label.clear();
                    }
                }
            });
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if theme::primary_button(ui, "Save").clicked() {
                if let Some(d) = self.draft.take() {
                    if let Some(session) = self.session.as_mut() {
                        match session.save_item(d.vault_id, d.item.clone(), d.replace) {
                            Ok(()) => {
                                session.selected_item = Some(d.item.id);
                                self.error = None;
                                self.broker_refresh_profile();
                            }
                            Err(e) => {
                                self.error = Some(Self::map_err(e));
                                self.draft = Some(d);
                            }
                        }
                    }
                }
            }
            if theme::ghost_button(ui, "Cancel").clicked() {
                self.draft = None;
                if let Some(s) = self.session.as_mut() {
                    s.clear_reveal();
                }
            }
        });
    }
}

fn password_edit(ui: &mut Ui, id: impl std::fmt::Debug + std::hash::Hash, value: &mut String) {
    let output = TextEdit::singleline(value)
        .password(true)
        .desired_width(ui.available_width().min(360.0))
        .id_source(id)
        .show(ui);
    let mut state = output.state;
    state.clear_undoer();
    state.store(ui.ctx(), output.response.id);
}

fn secret_mask() -> egui::RichText {
    egui::RichText::new("••••••••").color(theme::INK_MUTED)
}

fn zeroize_string(s: &mut String) {
    use zeroize::Zeroize;
    s.zeroize();
}

/// Clipboard write for non-secret strings only (field refs, not values).
fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|_| "Clipboard unavailable".to_string())?;
    cb.set_text(text.to_string())
        .map_err(|_| "Could not write clipboard".to_string())?;
    Ok(())
}

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1040.0, 700.0])
            .with_min_inner_size([800.0, 520.0])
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
