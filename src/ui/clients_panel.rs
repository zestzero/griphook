//! Broker clients window.

use iced::widget::{column, row, scrollable, text, Space};
use iced::Element;

use crate::theme;

use super::app::App;
use super::message::Message;
use super::widgets::plain_input;

pub fn view_clients<'a>(app: &'a App) -> Option<Element<'a, Message>> {
    if !app.show_clients {
        return None;
    }

    let clients_snapshot = app
        .session
        .as_ref()
        .map(|s| s.clients.clients.clone())
        .unwrap_or_default();

    let mut col = column![
        theme::meta(
            "Register a project path so skills can request runs. Secrets never leave Griphook without approval.",
        ),
    ]
    .spacing(8);

    if let Some(err) = &app.clients_error {
        col = col.push(theme::error_line(err.clone()));
    }
    if let Some(sec) = &app.last_client_secret {
        col = col
            .push(theme::warn_line(
                "Client secret (copy once; used to sign request_run):",
            ))
            .push(text(sec.as_str()).size(11))
            .push(row![
                theme::ghost_btn("Copy secret").on_press(Message::CopyClientSecret),
                theme::ghost_btn("Dismiss secret").on_press(Message::DismissClientSecret),
            ]);
    }

    col = col.push(
        row![
            plain_input(
                &app.new_client_name,
                "Name (e.g. my-app skill)",
                Message::ClientName,
            ),
            plain_input(
                &app.new_client_path,
                "/absolute/project/path",
                Message::ClientPath,
            ),
            theme::primary_btn("Register").on_press(Message::RegisterClient),
        ]
        .spacing(8),
    );

    let mut list = column![].spacing(6);
    if clients_snapshot.is_empty() {
        list = list.push(theme::body("No clients yet"));
    } else {
        for c in clients_snapshot {
            let id = c.client_id;
            let en = c.enabled;
            let name = c.name.clone();
            let path = c.root_path.clone();
            let inner = column![
                text(name).size(14),
                theme::meta(format!("id {}", c.client_id)),
                theme::meta(path),
                theme::meta(if c.enabled { "enabled" } else { "disabled" }),
                row![
                    theme::ghost_btn(if en { "Disable" } else { "Enable" })
                        .on_press(Message::ClientToggle(id, !en)),
                    theme::danger_btn("Remove").on_press(Message::ClientRemove(id)),
                ]
                .spacing(8),
            ]
            .spacing(4);
            list = list.push(theme::nested_card(inner));
        }
    }

    col = col
        .push(scrollable(list).height(iced::Length::Fixed(280.0)))
        .push(theme::secondary_btn("Close").on_press(Message::CloseClients));

    Some(dialog_frame("Broker clients", col))
}

fn dialog_frame<'a>(
    title: &'a str,
    body: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    use iced::widget::{container, stack};
    let card = container(
        column![text(title).size(16), body.into(),]
            .spacing(12)
            .padding(4),
    )
    .padding(20)
    .width(iced::Length::Fixed(560.0))
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(theme::SURFACE_RAISED)),
        border: iced::Border {
            color: theme::BORDER,
            width: 1.5,
            radius: 12.0.into(),
        },
        ..Default::default()
    });

    stack![
        container(Space::new())
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(iced::Color::from_rgba(
                    0.0, 0.0, 0.0, 0.55,
                ))),
                ..Default::default()
            }),
        container(card)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .center_x(iced::Length::Fill)
            .center_y(iced::Length::Fill),
    ]
    .into()
}