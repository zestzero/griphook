//! Broker approval modal.

use eframe::egui::{self, Ui};

use crate::broker::Decision;
use crate::theme;

use super::GriphookApp;

impl GriphookApp {
    pub(crate) fn ui_approvals(&mut self, ui: &mut Ui) {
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
}
