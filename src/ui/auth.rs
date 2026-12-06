//! Setup, unlock, change-passphrase screens.

use eframe::egui::{self, Ui};

use crate::theme;

use super::widgets::{password_edit, zeroize_string};
use super::{GriphookApp, Screen};

impl GriphookApp {
    pub(crate) fn ui_setup(&mut self, ui: &mut Ui) {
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

    pub(crate) fn ui_unlock(&mut self, ui: &mut Ui) {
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

    pub(crate) fn ui_change_pass(&mut self, ui: &mut Ui) {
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
}
