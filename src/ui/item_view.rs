//! Read-only item detail pane.

use eframe::egui::{self, Ui};
use uuid::Uuid;

use crate::clients::field_ref;
use crate::model::FieldKind;
use crate::session::Clocks;
use crate::theme;

use super::widgets::{copy_text_to_clipboard, secret_mask};
use super::{GriphookApp, ItemDraft};

impl GriphookApp {
    pub(crate) fn ui_item_view(&mut self, ui: &mut Ui, item_id: Uuid, clocks: Clocks) {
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

        let mut edit = false;
        let mut move_it = false;
        let mut delete_it = false;
        let mut hide = false;
        let mut reveal: Option<Uuid> = None;

        ui.horizontal_wrapped(|ui| {
            ui.label(theme::title(item.title.clone()));
            theme::category_chip(ui, item.category.label());
            ui.add_space(8.0);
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
        ui.label(theme::meta(format!("Vault · {vault_name}")));
        ui.add_space(16.0);

        egui::ScrollArea::vertical()
            .id_salt("item_view")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                for field in &item.fields {
                    theme::field_block(ui, |ui| {
                        ui.label(
                            egui::RichText::new(&field.label)
                                .size(12.0)
                                .color(theme::INK_MUTED),
                        );
                        ui.add_space(4.0);
                        if field.kind.is_concealed() {
                            let revealing = revealing_field == Some(field.id);
                            if revealing {
                                if field.kind.is_multiline() {
                                    ui.add(
                                        egui::Label::new(field.value.as_str())
                                            .selectable(false)
                                            .wrap(),
                                    );
                                } else {
                                    ui.add(
                                        egui::Label::new(field.value.as_str())
                                            .selectable(false),
                                    );
                                }
                                ui.add_space(4.0);
                                if theme::ghost_button(ui, "Hide").clicked() {
                                    hide = true;
                                }
                            } else {
                                ui.label(secret_mask());
                                ui.add_space(4.0);
                                if theme::ghost_button(ui, "Reveal").clicked() {
                                    reveal = Some(field.id);
                                }
                            }
                        } else {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(field.value.as_str())
                                        .size(15.0)
                                        .color(theme::INK),
                                )
                                .selectable(false)
                                .wrap(),
                            );
                        }
                        let ref_s = field_ref(item.id, field.id);
                        ui.add_space(4.0);
                        ui.label(theme::meta("Ref"));
                        ui.horizontal_wrapped(|ui| {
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
}
