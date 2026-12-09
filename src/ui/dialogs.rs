//! Confirm / rename / move overlays.

use iced::widget::{column, row, text, Space};
use iced::{Element, Length};

use crate::theme;

use super::app::App;
use super::message::Message;
use super::widgets::plain_input;

pub fn view_dialogs<'a>(app: &'a App) -> Option<Element<'a, Message>> {
    if let Some(_vid) = app.confirm_delete_vault {
        return Some(modal(
            "Delete vault?",
            column![
                theme::body("Delete this empty vault?"),
                row![
                    theme::danger_btn("Delete").on_press(Message::DeleteVaultConfirmed),
                    theme::ghost_btn("Cancel").on_press(Message::DeleteVaultCancel),
                ]
                .spacing(10),
            ]
            .spacing(12),
        ));
    }
    if let Some(_iid) = app.confirm_delete_item {
        return Some(modal(
            "Delete item?",
            column![
                theme::body("Delete this item from the current snapshot?"),
                row![
                    theme::danger_btn("Delete").on_press(Message::DeleteItemConfirmed),
                    theme::ghost_btn("Cancel").on_press(Message::DeleteItemCancel),
                ]
                .spacing(10),
            ]
            .spacing(12),
        ));
    }
    if app.rename_vault_id.is_some() {
        return Some(modal(
            "Rename vault",
            column![
                plain_input(
                    &app.rename_vault_name,
                    "Name",
                    Message::RenameVaultName,
                ),
                row![
                    theme::primary_btn("Save").on_press(Message::RenameVaultSave),
                    theme::ghost_btn("Cancel").on_press(Message::RenameVaultCancel),
                ]
                .spacing(10),
            ]
            .spacing(12),
        ));
    }
    if let Some(_iid) = app.move_item_id {
        let vaults: Vec<_> = app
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
        let mut col = column![theme::body("Choose destination vault")].spacing(8);
        for (vid, name) in vaults {
            col = col.push(
                theme::secondary_btn(&name).on_press(Message::MoveItemTo(vid)),
            );
        }
        col = col.push(theme::ghost_btn("Cancel").on_press(Message::MoveItemCancel));
        return Some(modal("Move item", col));
    }
    None
}

fn modal<'a>(
    title: &'a str,
    body: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    use iced::widget::{container, stack};
    let card = container(
        column![
            text(title).size(16),
            body.into(),
        ]
        .spacing(12)
        .padding(4),
    )
    .padding(20)
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::SURFACE_RAISED)),
        border: iced::Border {
            color: theme::BORDER,
            width: 1.5,
            radius: 12.0.into(),
        },
        ..Default::default()
    })
    .width(Length::Fixed(420.0));

    stack![
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(iced::Color::from_rgba(
                    0.0, 0.0, 0.0, 0.6,
                ))),
                ..Default::default()
            }),
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    ]
    .into()
}