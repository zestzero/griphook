//! Setup, unlock, change-passphrase views.

use iced::widget::{column, row, Column, Space};
use iced::{Element, Length};

use crate::theme;

use super::app::App;
use super::message::Message;
use super::widgets::{input_remount_id, secure_input};

pub fn view_shell_loading<'a>() -> Element<'a, Message> {
    auth_shell(column![
        theme::title("Griphook"),
        theme::meta("Starting…"),
    ])
}

pub fn view_shell_fatal<'a>(msg: &str) -> Element<'a, Message> {
    auth_shell(column![
        theme::title("Griphook"),
        theme::error_line(msg.to_string()),
    ])
}

pub fn view_setup<'a>(app: &'a App) -> Element<'a, Message> {
    let epoch = app.input_epoch;
    let mut col: Column<Message> = column![
        theme::title("Create profile"),
        theme::meta(
            "Encrypted credentials for this macOS account only. Run untrusted AI agents under a separate standard user (or VM). App lock does not protect a same-user agent.",
        ),
        theme::body("Long random passphrase (15–1024 bytes). There is no recovery."),
        theme::meta("Passphrase"),
        secure_input(
            &app.setup_pass,
            "Passphrase",
            input_remount_id("setup_pass", epoch),
            Message::SetupPass,
        ),
        theme::meta("Confirm"),
        secure_input(
            &app.setup_confirm,
            "Confirm",
            input_remount_id("setup_confirm", epoch),
            Message::SetupConfirm,
        ),
        Space::new().height(Length::Fixed(8.0)),
    ]
    .spacing(8)
    .max_width(440);

    if let Some(err) = &app.error {
        col = col.push(theme::error_line(err.clone()));
    }

    col = col.push(theme::primary_btn("Create profile").on_press(Message::CreateProfile));
    auth_shell(col)
}

pub fn view_unlock<'a>(app: &'a App) -> Element<'a, Message> {
    let epoch = app.input_epoch;
    let mut col: Column<Message> = column![
        theme::title("Unlock"),
        theme::meta("Enter your profile passphrase."),
        theme::meta("Passphrase"),
        secure_input(
            &app.unlock_pass,
            "Passphrase",
            input_remount_id("unlock_pass", epoch),
            Message::UnlockPass,
        ),
        Space::new().height(Length::Fixed(8.0)),
    ]
    .spacing(8)
    .max_width(440);

    if let Some(err) = &app.error {
        col = col.push(theme::error_line(err.clone()));
    }

    col = col.push(theme::primary_btn("Unlock").on_press(Message::Unlock));
    auth_shell(col)
}

pub fn view_change_pass<'a>(app: &'a App) -> Element<'a, Message> {
    let epoch = app.input_epoch;
    let mut col = column![
        theme::title("Change passphrase"),
        theme::meta("Current"),
        secure_input(
            &app.change_cur,
            "Current",
            input_remount_id("change_cur", epoch),
            Message::ChangeCur,
        ),
        theme::meta("New"),
        secure_input(
            &app.change_new,
            "New",
            input_remount_id("change_new", epoch),
            Message::ChangeNew,
        ),
        theme::meta("Confirm"),
        secure_input(
            &app.change_confirm,
            "Confirm",
            input_remount_id("change_confirm", epoch),
            Message::ChangeConf,
        ),
    ]
    .spacing(8)
    .max_width(440);

    if let Some(err) = &app.error {
        col = col.push(theme::error_line(err.clone()));
    }

    col = col.push(
        row![
            theme::primary_btn("Save and lock").on_press(Message::ChangePassSave),
            theme::ghost_btn("Cancel").on_press(Message::ChangePassCancel),
        ]
        .spacing(10),
    );

    theme::surface_card(col).into()
}

fn auth_shell<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    use iced::widget::container;
    container(
        container(content)
            .width(Length::Shrink)
            .padding(20)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Background::Color(crate::theme::SURFACE)),
                border: iced::Border {
                    color: crate::theme::BORDER,
                    width: 1.5,
                    radius: 14.0.into(),
                },
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .style(|_| iced::widget::container::Style {
        background: Some(iced::Background::Color(crate::theme::PAGE)),
        ..Default::default()
    })
    .into()
}