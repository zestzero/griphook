//! Shared iced widgets (no secrets out).

use iced::widget::{row, text, text_input, Id, Space};
use iced::{Element, Length};

use crate::theme;

/// Input vs trailing space portions for ~[`theme::FIELD_WIDTH_FRAC`] of parent row width.
fn field_width_portions() -> (u16, u16) {
    const DENOM: u16 = 10;
    let input = (theme::FIELD_WIDTH_FRAC * f32::from(DENOM)).round() as u16;
    (input, DENOM.saturating_sub(input))
}

fn field_row<'a, Message: Clone + 'a>(
    input: iced::widget::TextInput<'a, Message>,
) -> Element<'a, Message> {
    let (inp, gap) = field_width_portions();
    row![
        input.width(Length::FillPortion(inp)),
        Space::new().width(Length::FillPortion(gap)),
    ]
    .width(Length::Fill)
    .into()
}

pub fn zeroize_string(s: &mut String) {
    use zeroize::Zeroize;
    s.zeroize();
}

pub fn secret_mask<'a, Message: Clone + 'a>() -> Element<'a, Message> {
    text("••••••••").color(theme::INK_MUTED).into()
}

pub fn copy_text_to_clipboard(text_value: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|_| "Clipboard unavailable".to_string())?;
    cb.set_text(text_value.to_string())
        .map_err(|_| "Could not write clipboard".to_string())?;
    Ok(())
}

pub fn input_remount_id(name: &'static str, epoch: u64) -> Id {
    Id::from(format!("{name}:{epoch}"))
}

pub fn plain_input<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    field_row(
        text_input(placeholder, value)
            .on_input(on_change)
            .padding(8),
    )
}

pub fn plain_input_remount<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    id: Id,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    field_row(
        text_input(placeholder, value)
            .on_input(on_change)
            .padding(8)
            .id(id),
    )
}

pub fn secure_input<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    remount_id: Id,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    field_row(
        text_input(placeholder, value)
            .on_input(on_change)
            .secure(true)
            .padding(8)
            .id(remount_id),
    )
}

pub fn multiline_input<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    plain_input(value, placeholder, on_change)
}

pub fn field_input<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    secret: bool,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    if secret {
        field_row(
            text_input(placeholder, value)
                .on_input(on_change)
                .secure(true)
                .padding(8),
        )
    } else {
        plain_input(value, placeholder, on_change)
    }
}

pub fn field_input_remount<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    secret: bool,
    remount_id: Id,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    if secret {
        secure_input(value, placeholder, remount_id, on_change)
    } else {
        plain_input_remount(value, placeholder, remount_id, on_change)
    }
}