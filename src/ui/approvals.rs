//! Broker approval modal.

use iced::widget::{column, row, scrollable, text, Space};
use iced::Element;

use crate::broker::Decision;
use crate::theme;

use super::app::App;
use super::message::Message;

pub fn view_approvals<'a>(app: &'a App) -> Option<Element<'a, Message>> {
    let broker = app.broker.as_ref()?;
    let pending = broker.pending_approvals();
    if pending.is_empty() {
        return None;
    }

    let mut col = column![
        theme::meta(
            "A registered client wants to run a command with vault refs. Secrets stay in Griphook.",
        ),
    ]
    .spacing(8);

    if let Some(w) = &app.broker_warning {
        col = col.push(theme::warn_line(w.clone()));
    }

    for p in &pending {
        let req_id = p.request_id;
        let client_name = p.client_name.clone();
        let cwd = p.cwd.clone();
        let cmd = p.command.join(" ");
        let mut inner = column![
            theme::section(format!("Client: {client_name}")),
            theme::meta(format!("cwd {cwd}")),
            theme::meta(format!("cmd {cmd}")),
        ]
        .spacing(4);
        for b in &p.bindings {
            inner = inner.push(theme::meta(format!(
                "{} ← {} / {} ({})",
                b.env, b.item_title, b.field_label, b.ref_str
            )));
        }
        inner = inner.push(
            row![
                theme::danger_btn("Deny").on_press(Message::ApprovalDecision(req_id, Decision::Deny)),
                theme::secondary_btn("Once")
                    .on_press(Message::ApprovalDecision(req_id, Decision::AllowOnce)),
                theme::ghost_btn("5 min").on_press(Message::ApprovalDecision(
                    req_id,
                    Decision::AllowTtl(std::time::Duration::from_secs(300)),
                )),
                theme::ghost_btn("15 min").on_press(Message::ApprovalDecision(
                    req_id,
                    Decision::AllowTtl(std::time::Duration::from_secs(900)),
                )),
                theme::primary_btn("60 min").on_press(Message::ApprovalDecision(
                    req_id,
                    Decision::AllowTtl(std::time::Duration::from_secs(3600)),
                )),
            ]
            .spacing(6),
        );
        col = col.push(theme::nested_card(inner));
    }

    Some(dialog_frame(
        "Broker approval",
        scrollable(col).height(iced::Length::Fixed(400.0)),
    ))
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
    .width(iced::Length::Fixed(520.0))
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