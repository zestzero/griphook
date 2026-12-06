//! Broker client registration window.

use eframe::egui::{self, TextEdit, Ui};
use uuid::Uuid;

use crate::theme;

use super::widgets::copy_text_to_clipboard;
use super::GriphookApp;

impl GriphookApp {
    pub(crate) fn ui_clients(&mut self, ui: &mut Ui) {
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
                if let Some(sec) = &self.last_client_secret {
                    ui.label(theme::warn_text(
                        "Client secret (copy once; used to sign request_run):",
                    ));
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(sec.as_str())
                                .monospace()
                                .size(11.0)
                                .color(theme::INK),
                        )
                        .selectable(true),
                    );
                    if theme::ghost_button(ui, "Copy secret").clicked() {
                        let _ = copy_text_to_clipboard(sec);
                    }
                    if theme::ghost_button(ui, "Dismiss secret").clicked() {
                        self.last_client_secret = None;
                    }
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
                    Ok((id, secret)) => {
                        if let Err(e) = s.clients.save(&s.store) {
                            self.clients_error = Some(e.to_string());
                        } else {
                            self.new_client_name.clear();
                            self.new_client_path.clear();
                            self.clients_error = None;
                            s.status = Some(format!(
                                "Registered client {id} — copy secret now (not shown again)"
                            ));
                            self.last_client_secret = Some(secret);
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
}
