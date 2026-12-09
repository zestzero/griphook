//! Read-only item detail.

use iced::widget::{column, row, text};
use iced::Element;

use crate::clients::field_ref;
use crate::theme;

use super::app::App;
use super::message::Message;
use super::widgets::secret_mask;
use uuid::Uuid;

pub fn view_item(app: &App, item_id: Uuid) -> Element<'_, Message> {
    let Some((item, _vault_id, vault_name)) = app.session.as_ref().and_then(|session| {
        let unlocked = session.unlocked.as_ref()?;
        let (vi, ii) = unlocked.profile.find_item(item_id).ok()?;
        Some((
            unlocked.profile.vaults[vi].items[ii].clone(),
            unlocked.profile.vaults[vi].id,
            unlocked.profile.vaults[vi].name.clone(),
        ))
    }) else {
        return theme::body("Item not found").into();
    };

    let revealing_field = app.session.as_ref().and_then(|s| {
        s.reveal.as_ref().and_then(|r| {
            if r.item_id == item.id {
                Some(r.field_id)
            } else {
                None
            }
        })
    });

    let header = row![
        theme::title(item.title.clone()),
        theme::category_chip(item.category.label()),
        iced::widget::Space::new().width(iced::Length::Fixed(8.0)),
        theme::primary_btn("Edit").on_press(Message::EditItem(item.id)),
        theme::secondary_btn("Move").on_press(Message::MoveItem(item.id)),
        theme::ghost_btn("Delete").on_press(Message::RequestDeleteItem(item.id)),
    ]
    .spacing(8);

    let mut fields_col = column![header, theme::meta(format!("Vault · {vault_name}")),].spacing(12);

    for field in item.fields {
        let mut block = column![theme::meta(field.label.clone())].spacing(4);

        if field.kind.is_concealed() {
            let revealing = revealing_field == Some(field.id);
            if revealing {
                block = block.push(text(field.value.as_str().to_string()).size(15));
                block = block.push(
                    theme::ghost_btn("Hide").on_press(Message::HideReveal),
                );
            } else {
                block = block.push(secret_mask());
                block = block.push(
                    theme::ghost_btn("Reveal").on_press(Message::RevealField(field.id)),
                );
            }
        } else {
            block = block.push(text(field.value.as_str().to_string()).size(15));
        }

        let ref_s = field_ref(item.id, field.id);
        block = block
            .push(theme::meta("Ref"))
            .push(
                row![
                    text(ref_s.clone()).size(11).color(theme::INK_MUTED),
                    theme::ghost_btn("Copy ref").on_press(Message::CopyFieldRef(ref_s)),
                ]
                .spacing(8),
            );

        fields_col = fields_col.push(theme::nested_card(block.spacing(4)));
    }

    fields_col.spacing(10).into()
}