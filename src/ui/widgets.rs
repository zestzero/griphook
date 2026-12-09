//! Shared iced widgets (no secrets out).

use iced::widget::{text, text_input};
use iced::{Element, Length};

use crate::theme;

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

pub fn plain_input<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .on_input(on_change)
        .padding(8)
        .width(Length::FillPortion(8))
        .into()
}

pub fn secure_input<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .on_input(on_change)
        .secure(true)
        .padding(8)
        .width(Length::FillPortion(8))
        .into()
}

pub fn field_input<'a, Message: Clone + 'a>(
    value: &'a str,
    placeholder: &'a str,
    secret: bool,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    if secret {
        secure_input(value, placeholder, on_change)
    } else {
        plain_input(value, placeholder, on_change)
    }
}