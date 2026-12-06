//! Confirm/rename/move dialogs.

use eframe::egui::{self, Ui};
use uuid::Uuid;

use crate::theme;

use super::GriphookApp;

impl GriphookApp {
    pub(crate) fn ui_dialogs(&mut self, ui: &mut Ui) {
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
}
