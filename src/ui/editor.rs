//! Item create/edit form.

use iced::widget::{column, row, scrollable, text, Space};
use iced::{Element, Length};

use crate::model::{Category, FieldKind};
use crate::theme;

use super::app::App;
use super::message::Message;
use super::widgets::{
    field_input, field_input_remount, input_remount_id, multiline_input, plain_input, secret_mask,
};

pub fn view_editor<'a>(app: &'a App) -> Element<'a, Message> {
    let Some(draft) = app.draft.as_ref() else {
        return theme::body("No draft").into();
    };

    let heading = if draft.replace.is_some() {
        "Edit item"
    } else {
        "New item"
    };

    let revealing_field = app.session.as_ref().and_then(|s| {
        s.reveal.as_ref().and_then(|r| {
            if r.item_id == draft.item.id {
                Some(r.field_id)
            } else {
                None
            }
        })
    });

    let mut col = column![
        row![
            theme::title(heading),
            theme::category_chip(draft.item.category.label()),
        ]
        .spacing(8),
        theme::meta("Title"),
        plain_input(&draft.item.title, "Title", Message::EditorTitle),
    ]
    .spacing(8);

    let remount_epoch = app.input_epoch;
    for (idx, field) in draft.item.fields.iter().enumerate() {
        col = col.push(view_field(
            draft,
            idx,
            field,
            revealing_field,
            remount_epoch,
        ));
    }

    let kind = draft.new_custom_kind;
    col = col
        .push(Space::new().height(Length::Fixed(8.0)))
        .push(theme::meta("Custom field"))
        .push(plain_input(
            &draft.new_custom_label,
            "Custom field",
            Message::EditorCustomLabel,
        ))
        .push(
            row![
                theme::ghost_btn("text").on_press(Message::EditorCustomKind(FieldKind::Text)),
                theme::ghost_btn("concealed")
                    .on_press(Message::EditorCustomKind(FieldKind::Concealed)),
                theme::ghost_btn("multiline")
                    .on_press(Message::EditorCustomKind(FieldKind::MultilineConcealed)),
                theme::meta(format!(
                    "kind: {}",
                    match kind {
                        FieldKind::Text => "text",
                        FieldKind::Concealed => "concealed",
                        FieldKind::MultilineConcealed => "multiline",
                    }
                )),
                theme::ghost_btn("Add field").on_press(Message::EditorAddCustomField),
            ]
            .spacing(8),
        )
        .push(
            row![
                theme::primary_btn("Save").on_press(Message::EditorSave),
                theme::ghost_btn("Cancel").on_press(Message::EditorCancel),
            ]
            .spacing(10),
        );

    scrollable(col.spacing(10)).into()
}

fn view_field<'a>(
    draft: &'a super::app::ItemDraft,
    idx: usize,
    field: &'a crate::model::Field,
    revealing_field: Option<uuid::Uuid>,
    remount_epoch: u64,
) -> Element<'a, Message> {
    let editing = draft.editing_secret.contains(&field.id);
    let preset_len = match draft.item.category {
        Category::Login => 3,
        Category::ApiCredential | Category::SshKey => 2,
        Category::SecureNote => 1,
    };

    let mut block = column![theme::meta(&field.label)].spacing(4);

    if field.kind.is_concealed() && !editing {
        let revealing = revealing_field == Some(field.id);
        if revealing {
            block = block
                .push(text(field.value.as_str()).size(15))
                .push(row![
                    theme::ghost_btn("Hide").on_press(Message::HideReveal),
                    theme::ghost_btn("Edit value")
                        .on_press(Message::EditorStartSecretEdit(field.id)),
                ]);
        } else {
            block = block
                .push(secret_mask())
                .push(row![
                    theme::ghost_btn("Reveal").on_press(Message::RevealField(field.id)),
                    theme::ghost_btn("Edit value")
                        .on_press(Message::EditorStartSecretEdit(field.id)),
                ]);
        }
    } else if field.kind.is_multiline() {
        let remount = input_remount_id("editor-multiline", remount_epoch.saturating_add(idx as u64));
        if field.kind.is_concealed() {
            // iced has no multiline secure widget; mask single-line editor for concealed notes.
            block = block.push(field_input_remount(
                field.value.as_str(),
                "Value",
                true,
                remount,
                move |v| Message::EditorField { idx, value: v },
            ));
        } else {
            block = block.push(multiline_input(
                field.value.as_str(),
                "Value",
                move |v| Message::EditorField { idx, value: v },
            ));
        }
        let mut actions = row![
            theme::ghost_btn("Paste").on_press(Message::EditorPasteField(idx)),
        ]
        .spacing(8);
        if field.kind.is_concealed() {
            actions = actions.push(
                theme::ghost_btn("Done editing")
                    .on_press(Message::EditorStopSecretEdit(field.id)),
            );
        }
        block = block.push(actions);
    } else if field.kind.is_concealed() {
        let val = field.value.as_str();
        let remount = input_remount_id("editor-secret", remount_epoch.saturating_add(idx as u64));
        block = block
            .push(field_input_remount(
                val,
                "Value",
                true,
                remount,
                move |v| Message::EditorSecretField { idx, value: v },
            ))
            .push(row![
                theme::ghost_btn("Paste").on_press(Message::EditorPasteField(idx)),
                theme::ghost_btn("Done editing")
                    .on_press(Message::EditorStopSecretEdit(field.id)),
            ]);
    } else {
        let val = field.value.as_str();
        block = block
            .push(field_input(
                val,
                "Value",
                false,
                move |v| Message::EditorField { idx, value: v },
            ))
            .push(theme::ghost_btn("Paste").on_press(Message::EditorPasteField(idx)));
    }

    if idx >= preset_len {
        block = block.push(
            theme::ghost_btn("Remove field").on_press(Message::EditorRemoveField(field.id)),
        );
    }

    theme::nested_card(block).into()
}