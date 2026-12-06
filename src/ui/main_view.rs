//! Unlocked main shell: top bar, nav, list, detail.

use eframe::egui::{self, Ui};
use uuid::Uuid;

use crate::model::{Category, FieldKind};
use crate::session::{Clocks, Session};
use crate::theme;

use super::{GriphookApp, ItemDraft, Screen};

impl GriphookApp {
    pub(crate) fn ui_main(&mut self, ui: &mut Ui, clocks: Clocks) {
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
        let selected_category = self.session.as_ref().and_then(|s| s.selected_category);
        let selected_item = self.session.as_ref().and_then(|s| s.selected_item);
        let hits = self.session.as_ref().map(|s| s.search()).unwrap_or_default();
        let status = self.session.as_ref().and_then(|s| s.status.clone());

        enum Action {
            SelectAllVaults,
            SelectVault(Uuid),
            SelectAllCategories,
            SelectCategory(Category),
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
                // —— Slim top strip: status + utilities ——
                theme::top_bar_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(err) = &self.error {
                            ui.label(theme::error_text(err.clone()));
                        } else if let Some(status) = &status {
                            ui.label(theme::warn_text(status.clone()));
                        } else {
                            ui.label(theme::meta("Local sealed vault"));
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
                        });
                    });
                });

                ui.add_space(8.0);

                // —— Three columns: nav | list | detail ——
                ui.horizontal_top(|ui| {
                    let total_w = ui.available_width();
                    let nav_w = theme::NAV_WIDTH;
                    let splitter_w = theme::SPLITTER_HIT;
                    let min_list = 200.0;
                    let min_detail = 360.0;
                    let max_list =
                        (total_w - nav_w - 8.0 - splitter_w - min_detail).max(min_list);
                    self.list_split_width = self.list_split_width.clamp(min_list, max_list);
                    let list_w = self.list_split_width;

                    // Nav rail
                    theme::nav_pane_frame().show(ui, |ui| {
                        ui.set_width(nav_w);
                        ui.set_max_width(nav_w);
                        ui.set_min_height(ui.available_height());
                        theme::column(ui, |ui| {
                            ui.label(
                                egui::RichText::new("Griphook")
                                    .size(18.0)
                                    .strong()
                                    .color(theme::INK),
                            );
                            ui.add_space(12.0);
                            ui.label(theme::meta("Vaults"));
                            ui.add_space(4.0);
                            if theme::nav_row(ui, "All vaults", selected_vault.is_none()).clicked()
                            {
                                actions.push(Action::SelectAllVaults);
                            }
                            for (id, name, count) in &profile_vaults {
                                let label = format!("{name} ({count})");
                                if theme::nav_row(ui, &label, selected_vault == Some(*id))
                                    .clicked()
                                {
                                    actions.push(Action::SelectVault(*id));
                                }
                            }
                            ui.add_space(6.0);
                            if theme::ghost_button(ui, "+ Vault").clicked() {
                                actions.push(Action::ToggleAddVault);
                            }
                            if self.show_add_vault {
                                ui.add_space(4.0);
                                let _ = theme::text_field(ui, &mut self.new_vault_name, "Vault name");
                                ui.horizontal(|ui| {
                                    if theme::primary_button(ui, "Add").clicked() {
                                        actions.push(Action::AddVault(self.new_vault_name.clone()));
                                    }
                                    if theme::ghost_button(ui, "Cancel").clicked() {
                                        actions.push(Action::ToggleAddVault);
                                    }
                                });
                            }
                            if let Some(vid) = selected_vault {
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if theme::ghost_button(ui, "Rename").clicked() {
                                        let name = profile_vaults
                                            .iter()
                                            .find(|(id, _, _)| *id == vid)
                                            .map(|(_, n, _)| n.clone())
                                            .unwrap_or_default();
                                        actions.push(Action::BeginRename(vid, name));
                                    }
                                    if theme::ghost_button(ui, "Delete").clicked() {
                                        actions.push(Action::ConfirmDeleteVault(vid));
                                    }
                                });
                            }

                            ui.add_space(16.0);
                            ui.label(theme::meta("Categories"));
                            ui.add_space(4.0);
                            if theme::nav_row(ui, "All", selected_category.is_none()).clicked() {
                                actions.push(Action::SelectAllCategories);
                            }
                            for c in Category::all() {
                                if theme::nav_row(
                                    ui,
                                    c.label(),
                                    selected_category == Some(c),
                                )
                                .clicked()
                                {
                                    actions.push(Action::SelectCategory(c));
                                }
                            }

                            let btn_h = theme::CTRL_HEIGHT + 12.0;
                            let spacer = (ui.available_height() - btn_h).max(12.0);
                            ui.add_space(spacer);
                            if theme::primary_button_wide(ui, "New item").clicked() {
                                actions.push(Action::NewItem);
                            }
                        });
                    });

                    ui.add_space(8.0);

                    // List pane
                    theme::list_pane_frame().show(ui, |ui| {
                        ui.set_width(list_w);
                        ui.set_max_width(list_w);
                        ui.set_min_height(ui.available_height());
                        theme::column(ui, |ui| {
                            if theme::text_field(ui, &mut query, "Search titles…").changed() {
                                actions.push(Action::SetQuery(query.clone()));
                            }
                            ui.add_space(10.0);
                            ui.label(theme::meta(format!("{} items", hits.len())));
                            ui.add_space(6.0);
                            egui::ScrollArea::vertical()
                                .id_salt("item_list")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_max_width(ui.available_width());
                                    if hits.is_empty() {
                                        ui.label(theme::body("No items"));
                                        ui.label(theme::meta(
                                            "Create one from New item, or change vault/category.",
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
                                            ui.add_space(4.0);
                                        }
                                    }
                                });
                        });
                    });

                    theme::v_splitter(ui, &mut self.list_split_width, min_list, max_list);

                    let detail_w = (total_w
                        - nav_w
                        - 8.0
                        - self.list_split_width
                        - splitter_w)
                        .max(min_detail);
                    theme::detail_pane_frame().show(ui, |ui| {
                        ui.set_width(detail_w);
                        ui.set_max_width(detail_w);
                        ui.set_min_height(ui.available_height());
                        theme::column(ui, |ui| {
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
                                    "Choose a row in the list. Secrets stay masked until Reveal.",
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
                Action::SelectAllCategories => {
                    if let Some(s) = self.session.as_mut() {
                        s.selected_category = None;
                        s.clear_reveal();
                    }
                }
                Action::SelectCategory(cat) => {
                    if let Some(s) = self.session.as_mut() {
                        s.selected_category = Some(cat);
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
                    let category = selected_category.unwrap_or(Category::Login);
                    let vault_id = match selected_vault {
                        Some(v) => Some(v),
                        None if profile_vaults.len() == 1 => Some(profile_vaults[0].0),
                        None => {
                            self.error =
                                Some("Select a vault before creating an item".into());
                            None
                        }
                    };
                    if let Some(vault_id) = vault_id {
                        match Session::new_item_template(category, "Untitled") {
                            Ok(item) => {
                                self.draft = Some(ItemDraft {
                                    vault_id,
                                    replace: None,
                                    item,
                                    editing_secret: Vec::new(),
                                    new_custom_label: String::new(),
                                    new_custom_kind: FieldKind::Text,
                                });
                                if let Some(s) = self.session.as_mut() {
                                    s.clear_reveal();
                                }
                                self.error = None;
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
}
