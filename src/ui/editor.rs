//! Item create/edit form.

use eframe::egui::{self, TextEdit, Ui};
use uuid::Uuid;

use crate::model::{
    ensure_custom_field, remove_custom_field, Category, FieldKind, SecretString,
};
use crate::session::{take_paste_text, Clocks};
use crate::theme;

use super::widgets::{password_edit, secret_mask};
use super::GriphookApp;

impl GriphookApp {
    pub(crate) fn ui_editor(&mut self, ui: &mut Ui, clocks: Clocks) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let heading = if draft.replace.is_some() {
            "Edit item"
        } else {
            "New item"
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::title(heading));
            theme::category_chip(ui, draft.item.category.label());
        });
        ui.add_space(12.0);

        theme::field_block(ui, |ui| {
            ui.label(theme::meta("Title"));
            ui.add_space(4.0);
            let _ = theme::text_field(ui, &mut draft.item.title, "Title");
        });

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

        egui::ScrollArea::vertical()
            .id_salt("item_editor")
            .auto_shrink([false, true])
            .max_width(ui.available_width().min(ui.max_rect().width()))
            .max_height((ui.available_height() - 80.0).max(120.0))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(ui.max_rect().width()));
                for (idx, field) in draft.item.fields.iter_mut().enumerate() {
                    theme::field_block(ui, |ui| {
                        ui.label(
                            egui::RichText::new(&field.label)
                                .size(12.0)
                                .color(theme::INK_MUTED),
                        );
                        ui.add_space(4.0);
                        let editing = draft.editing_secret.contains(&field.id);
                        if field.kind.is_concealed() && !editing {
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
                                            .selectable(false)
                                            .wrap(),
                                    );
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if theme::ghost_button(ui, "Hide").clicked() {
                                        hide_reveal = true;
                                    }
                                    if theme::ghost_button(ui, "Edit value").clicked() {
                                        start_edit = Some(field.id);
                                    }
                                });
                            } else {
                                ui.label(secret_mask());
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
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
                            theme::with_field_width(ui, |ui| {
                                let w = ui.available_width();
                                let output = TextEdit::multiline(&mut buf)
                                    .desired_width(w)
                                    .desired_rows(4)
                                    .id_source(format!("f_{}", field.id))
                                    .show(ui);
                                let mut state = output.state;
                                state.clear_undoer();
                                state.store(ui.ctx(), output.response.id);
                            });
                            field.value = SecretString::new(buf);
                            ui.horizontal_wrapped(|ui| {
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
                            ui.horizontal_wrapped(|ui| {
                                if theme::ghost_button(ui, "Paste").clicked() {
                                    paste_target = Some(idx);
                                }
                                if theme::ghost_button(ui, "Done editing").clicked() {
                                    stop_edit = Some(field.id);
                                }
                            });
                        } else {
                            let mut buf = field.value.as_str().to_string();
                            theme::with_field_width(ui, |ui| {
                                let w = ui.available_width();
                                let output = TextEdit::singleline(&mut buf)
                                    .desired_width(w)
                                    .clip_text(true)
                                    .margin(egui::Margin::symmetric(10, 8))
                                    .id_source(format!("f_{}", field.id))
                                    .show(ui);
                                let mut state = output.state;
                                state.clear_undoer();
                                state.store(ui.ctx(), output.response.id);
                            });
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
                }
            });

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
            ui.add_space(8.0);
            // Label + kind/Add; input width capped to parent.
            ui.set_max_width(ui.available_width().min(ui.max_rect().width()));
            theme::with_field_width(ui, |ui| {
                let w = ui.available_width();
                ui.add(
                    TextEdit::singleline(&mut draft.new_custom_label)
                        .hint_text("Custom field")
                        .desired_width(w)
                        .clip_text(true)
                        .margin(egui::Margin::symmetric(10, 8)),
                );
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("custom_kind")
                    .width(132.0)
                    .selected_text(match draft.new_custom_kind {
                        FieldKind::Text => "text",
                        FieldKind::Concealed => "concealed",
                        FieldKind::MultilineConcealed => "multiline",
                    })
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
                            "multiline",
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

        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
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
