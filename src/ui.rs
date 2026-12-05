//! Trusted owner desktop UI. No agent surfaces.

use eframe::egui::{self, TextEdit, Ui};
use uuid::Uuid;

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
    /// Field ids currently in "edit value" mode for concealed fields.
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
    rename_vault_id: Option<Uuid>,
    rename_vault_name: String,
    move_item_id: Option<Uuid>,
    change_pass_open: bool,
    change_cur: String,
    change_new: String,
    change_confirm: String,
    new_item_category: Category,
    new_item_title: String,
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
            rename_vault_id: None,
            rename_vault_name: String::new(),
            move_item_id: None,
            change_pass_open: false,
            change_cur: String::new(),
            change_new: String::new(),
            change_confirm: String::new(),
            new_item_category: Category::Login,
            new_item_title: String::new(),
        };
        match ProfileStore::open_default() {
            Ok(store) => {
                let session = Session::bootstrap(store);
                match session.has_profile() {
                    Ok(true) => app.screen = Screen::Unlock,
                    Ok(false) => app.screen = Screen::Setup,
                    Err(e) => app.screen = Screen::Fatal(e.to_string()),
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
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let clocks = Clocks::now();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                match &self.screen {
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
                }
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
                theme::shell_frame().show(ui, |ui| {
                    theme::card_frame().show(ui, |ui| {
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
        let total_items: usize = profile_vaults.iter().map(|(_, _, n)| *n).sum();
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
        }
        let mut actions = Vec::new();
        let mut query = self
            .session
            .as_ref()
            .map(|s| s.query.clone())
            .unwrap_or_default();

        theme::page_frame().show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            theme::shell_frame().show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    // —— Rail ——
                    theme::rail_frame().show(ui, |ui| {
                        ui.set_width(72.0);
                        ui.set_min_height(ui.available_height());
                        ui.vertical_centered(|ui| {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("G")
                                    .size(22.0)
                                    .strong()
                                    .color(theme::ACCENT),
                            );
                            ui.add_space(16.0);
                            if theme::rail_button(
                                ui,
                                "All vaults",
                                "All",
                                selected_vault.is_none(),
                            )
                            .clicked()
                            {
                                actions.push(Action::SelectAllVaults);
                            }
                            for (id, name, _) in &profile_vaults {
                                let label: String = name.chars().take(3).collect();
                                let selected = selected_vault == Some(*id);
                                if theme::rail_button(ui, name, &label, selected).clicked() {
                                    actions.push(Action::SelectVault(*id));
                                }
                            }
                            ui.add_space(ui.available_height().max(24.0) - 100.0);
                            if theme::rail_button(ui, "Change passphrase", "Key", false).clicked()
                            {
                                actions.push(Action::OpenChangePass);
                            }
                            if theme::rail_button(ui, "Lock", "Lock", false).clicked() {
                                actions.push(Action::Lock);
                            }
                        });
                    });

                    // —— Main canvas ——
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width().max(280.0) - 340.0);
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width() - 12.0);

                                theme::card_frame().show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            let heading = match selected_vault {
                                                Some(vid) => profile_vaults
                                                    .iter()
                                                    .find(|(id, _, _)| *id == vid)
                                                    .map(|(_, n, _)| n.as_str())
                                                    .unwrap_or("Vault"),
                                                None => "All vaults",
                                            };
                                            ui.label(theme::title(heading));
                                            ui.label(theme::meta(
                                                "Local encrypted vault · human session only",
                                            ));
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.add(
                                                    TextEdit::singleline(&mut query)
                                                        .hint_text("Search")
                                                        .desired_width(180.0),
                                                );
                                            },
                                        );
                                    });
                                    if query
                                        != self
                                            .session
                                            .as_ref()
                                            .map(|s| s.query.clone())
                                            .unwrap_or_default()
                                    {
                                        actions.push(Action::SetQuery(query.clone()));
                                    }
                                    if let Some(status) = &status {
                                        ui.add_space(6.0);
                                        ui.label(theme::warn_text(status.clone()));
                                    }
                                    if let Some(err) = &self.error {
                                        ui.add_space(4.0);
                                        ui.label(theme::error_text(err.clone()));
                                    }
                                });

                                ui.add_space(12.0);
                                ui.horizontal(|ui| {
                                    theme::metric_chip(
                                        ui,
                                        &profile_vaults.len().to_string(),
                                        "Vaults",
                                    );
                                    theme::metric_chip(ui, &total_items.to_string(), "Items");
                                    theme::metric_chip(
                                        ui,
                                        &hits.len().to_string(),
                                        "In this view",
                                    );
                                });

                                ui.add_space(12.0);
                                theme::card_frame().show(ui, |ui| {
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
                                        ui.add(
                                            TextEdit::singleline(&mut self.new_item_title)
                                                .hint_text("New item title")
                                                .desired_width(160.0),
                                        );
                                        if theme::primary_button(ui, "New item").clicked() {
                                            actions.push(Action::NewItem);
                                        }
                                    });
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            TextEdit::singleline(&mut self.new_vault_name)
                                                .hint_text("New vault name")
                                                .desired_width(160.0),
                                        );
                                        if theme::inverse_button(ui, "Add vault").clicked() {
                                            actions.push(Action::AddVault(
                                                self.new_vault_name.clone(),
                                            ));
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
                                    });
                                });

                                ui.add_space(12.0);
                                ui.label(theme::section("Items"));
                                ui.add_space(6.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("item_list")
                                    .max_height(ui.available_height() - 12.0)
                                    .show(ui, |ui| {
                                        if hits.is_empty() {
                                            theme::card_frame().show(ui, |ui| {
                                                ui.label(theme::body("No items yet"));
                                                ui.label(theme::meta(
                                                    "Create an item or pick another vault.",
                                                ));
                                            });
                                        } else {
                                            for h in &hits {
                                                let selected = selected_item == Some(h.item_id);
                                                let subtitle = format!(
                                                    "{} · {} · {}",
                                                    h.category.label(),
                                                    h.vault_name,
                                                    h.short_id
                                                );
                                                if theme::list_card(
                                                    ui,
                                                    selected,
                                                    &h.title,
                                                    &subtitle,
                                                )
                                                .clicked()
                                                {
                                                    actions.push(Action::SelectItem(h.item_id));
                                                }
                                                ui.add_space(8.0);
                                            }
                                        }
                                    });
                            });
                        });
                    });

                    // —— Detail ——
                    theme::detail_frame().show(ui, |ui| {
                        ui.set_width(340.0);
                        ui.set_min_height(ui.available_height());
                        if self.draft.is_some() {
                            self.ui_editor(ui, clocks);
                        } else if let Some(item_id) =
                            self.session.as_ref().and_then(|s| s.selected_item)
                        {
                            self.ui_item_view(ui, item_id, clocks);
                        } else {
                            ui.add_space(40.0);
                            ui.label(theme::section("Detail"));
                            ui.label(theme::meta(
                                "Select an item to view fields. Secrets stay masked until Reveal.",
                            ));
                        }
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
                            self.error = Some("Select a vault before creating an item".into());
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
            }
        }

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
                        Ok(()) => self.error = None,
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
                        if theme::inverse_button(ui, name).clicked() {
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
        ui.add_space(10.0);

        let mut edit = false;
        let mut move_it = false;
        let mut delete_it = false;
        let mut hide = false;
        let mut reveal: Option<Uuid> = None;

        ui.horizontal(|ui| {
            if theme::primary_button(ui, "Edit").clicked() {
                edit = true;
            }
            if theme::inverse_button(ui, "Move").clicked() {
                move_it = true;
            }
            if theme::ghost_button(ui, "Delete").clicked() {
                delete_it = true;
            }
        });
        ui.add_space(12.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            for field in &item.fields {
                theme::nested_frame().show(ui, |ui| {
                    ui.label(egui::RichText::new(&field.label).strong().color(theme::INK));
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
        ui.text_edit_singleline(&mut draft.item.title);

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

        for (idx, field) in draft.item.fields.iter_mut().enumerate() {
            theme::nested_frame().show(ui, |ui| {
                ui.label(egui::RichText::new(&field.label).strong().color(theme::INK));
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

        // Fix concealed single-line edit: password_edit needs &mut String on SecretString
        // The branch above called password_edit incorrectly — repaired below after loop via
        // re-read pattern is hard; SecretString should expose as_mut_string. Check model.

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
                        .hint_text("Custom field label")
                        .desired_width(140.0),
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

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([880.0, 560.0])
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
