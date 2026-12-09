//! Dark + lime tokens for iced. See DESIGN.md.

use iced::widget::{button, container, text};
use iced::{Background, Border, Color, Element, Length, Shadow, Theme};

// Surfaces (sRGB hex)
pub const PAGE: Color = color_hex(0x12, 0x12, 0x12);
pub const SURFACE: Color = color_hex(0x1E, 0x1E, 0x1E);
pub const SURFACE_RAISED: Color = color_hex(0x2A, 0x2A, 0x2A);
pub const BORDER: Color = color_hex(0x78, 0x78, 0x78);
pub const INK: Color = color_hex(0xF5, 0xF5, 0xF5);
pub const INK_MUTED: Color = color_hex(0xB8, 0xB8, 0xB8);
pub const ACCENT: Color = color_hex(0xC8, 0xF0, 0x42);
pub const ACCENT_DEEP: Color = color_hex(0xA8, 0xD1, 0x2A);
pub const ON_ACCENT: Color = color_hex(0x12, 0x12, 0x12);
pub const FOCUS: Color = color_hex(0xFF, 0xF5, 0x9D);
pub const DANGER: Color = color_hex(0xFF, 0x6B, 0x6B);
pub const WARN: Color = color_hex(0xE6, 0xC2, 0x3A);

pub const NAV_WIDTH: f32 = 220.0;
pub const CTRL_HEIGHT: f32 = 32.0;
pub const FIELD_WIDTH_FRAC: f32 = 0.8;

const fn color_hex(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

pub fn griphook_theme() -> Theme {
    Theme::custom(
        "Griphook",
        iced::theme::Palette {
            background: PAGE,
            text: INK,
            primary: ACCENT,
            success: ACCENT_DEEP,
            warning: WARN,
            danger: DANGER,
        },
    )
}

pub fn title<'a, Message: Clone + 'a>(s: impl ToString) -> Element<'a, Message> {
    text(s.to_string()).size(18).into()
}

pub fn section<'a, Message: Clone + 'a>(s: impl ToString) -> Element<'a, Message> {
    text(s.to_string()).size(15).into()
}

pub fn body<'a, Message: Clone + 'a>(s: impl ToString) -> Element<'a, Message> {
    text(s.to_string()).size(14).into()
}

pub fn meta<'a, Message: Clone + 'a>(s: impl ToString) -> Element<'a, Message> {
    text(s.to_string()).size(13).color(INK_MUTED).into()
}

pub fn error_line<'a, Message: Clone + 'a>(s: impl ToString) -> Element<'a, Message> {
    text(s.to_string()).size(14).color(DANGER).into()
}

pub fn warn_line<'a, Message: Clone + 'a>(s: impl ToString) -> Element<'a, Message> {
    text(s.to_string()).size(14).color(WARN).into()
}

pub fn page_container<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([10, 12])
        .style(|_| container::Style {
            background: Some(Background::Color(PAGE)),
            ..Default::default()
        })
        .into()
}

pub fn surface_card<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(content)
        .padding(16)
        .style(|_| container::Style {
            background: Some(Background::Color(SURFACE)),
            border: Border {
                color: BORDER,
                width: 1.5,
                radius: 14.0.into(),
            },
            shadow: Shadow::default(),
            ..Default::default()
        })
        .into()
}

pub fn nested_card<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(content)
        .padding(12)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(SURFACE_RAISED)),
            border: Border {
                color: BORDER,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub fn nav_pane<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(content)
        .width(Length::Fixed(NAV_WIDTH))
        .height(Length::Fill)
        .padding(14)
        .style(|_| container::Style {
            background: Some(Background::Color(SURFACE)),
            border: Border {
                color: BORDER,
                width: 1.0,
                radius: 16.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub fn detail_pane<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16)
        .style(|_| container::Style {
            background: Some(Background::Color(SURFACE)),
            border: Border {
                color: BORDER,
                width: 1.0,
                radius: 16.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub fn primary_btn<'a, Message: Clone + 'a>(label: impl ToString) -> button::Button<'a, Message> {
    button(text(label.to_string()).color(ON_ACCENT))
        .padding([8, 14])
        .style(|_, status| button_style(status, true, false))
}

pub fn primary_btn_wide<'a, Message: Clone + 'a>(label: impl ToString) -> button::Button<'a, Message> {
    button(text(label.to_string()).color(ON_ACCENT).width(Length::Fill))
        .width(Length::Fill)
        .padding([8, 14])
        .style(|_, status| button_style(status, true, false))
}

pub fn secondary_btn<'a, Message: Clone + 'a>(label: impl ToString) -> button::Button<'a, Message> {
    button(text(label.to_string()))
        .padding([8, 14])
        .style(|_, status| button_style(status, false, false))
}

pub fn ghost_btn<'a, Message: Clone + 'a>(label: impl ToString) -> button::Button<'a, Message> {
    button(text(label.to_string()).color(INK_MUTED))
        .padding([6, 10])
        .style(|_, status| button_style(status, false, true))
}

pub fn danger_btn<'a, Message: Clone + 'a>(label: impl ToString) -> button::Button<'a, Message> {
    button(text(label.to_string()).color(INK))
        .padding([8, 14])
        .style(|_, status| danger_button_style(status))
}

pub fn nav_btn<'a, Message: Clone + 'a>(label: impl ToString, selected: bool) -> button::Button<'a, Message> {
    let label = label.to_string();
    let t = if selected {
        text(label).color(ON_ACCENT).size(14)
    } else {
        text(label).color(INK_MUTED).size(14)
    };
    button(t)
        .width(Length::Fill)
        .padding([6, 10])
        .style(move |_, status| nav_button_style(status, selected))
}

fn button_style(
    status: button::Status,
    primary: bool,
    ghost: bool,
) -> button::Style {
    let mut base = button::Style {
        ..Default::default()
    };
    match status {
        button::Status::Active | button::Status::Pressed => {
            if primary {
                base.background = Some(Background::Color(ACCENT));
                base.text_color = ON_ACCENT;
                base.border = Border {
                    color: ACCENT_DEEP,
                    width: 1.5,
                    radius: 10.0.into(),
                };
            } else if ghost {
                base.background = None;
                base.text_color = INK_MUTED;
                base.border = Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 8.0.into(),
                };
            } else {
                base.background = Some(Background::Color(SURFACE_RAISED));
                base.text_color = INK;
                base.border = Border {
                    color: BORDER,
                    width: 1.0,
                    radius: 10.0.into(),
                };
            }
        }
        button::Status::Hovered => {
            if primary {
                base.background = Some(Background::Color(ACCENT));
                base.text_color = ON_ACCENT;
                base.border = Border {
                    color: FOCUS,
                    width: 2.0,
                    radius: 10.0.into(),
                };
            } else if ghost {
                base.background = None;
                base.text_color = INK;
                base.border = Border {
                    color: FOCUS,
                    width: 1.5,
                    radius: 8.0.into(),
                };
            } else {
                base.background = Some(Background::Color(color_hex(0x36, 0x36, 0x36)));
                base.text_color = INK;
                base.border = Border {
                    color: FOCUS,
                    width: 1.5,
                    radius: 10.0.into(),
                };
            }
        }
        button::Status::Disabled => {}
    }
    base
}

fn danger_button_style(status: button::Status) -> button::Style {
    let mut base = button::Style {
        ..Default::default()
    };
    base.text_color = INK;
    match status {
        button::Status::Active | button::Status::Pressed => {
            base.background = Some(Background::Color(DANGER));
            base.border = Border {
                color: DANGER,
                width: 1.0,
                radius: 10.0.into(),
            };
        }
        button::Status::Hovered => {
            base.background = Some(Background::Color(DANGER));
            base.border = Border {
                color: FOCUS,
                width: 2.0,
                radius: 10.0.into(),
            };
        }
        button::Status::Disabled => {}
    }
    base
}

fn nav_button_style(status: button::Status, selected: bool) -> button::Style {
    let mut base = button::Style {
        ..Default::default()
    };
    if selected {
        base.background = Some(Background::Color(ACCENT));
        base.text_color = ON_ACCENT;
        base.border = Border {
            color: ACCENT_DEEP,
            width: 1.5,
            radius: 10.0.into(),
        };
    } else {
        base.background = None;
        base.text_color = INK_MUTED;
        base.border = Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 10.0.into(),
        };
    }
    if matches!(status, button::Status::Hovered) && !selected {
        base.border = Border {
            color: FOCUS,
            width: 1.5,
            radius: 10.0.into(),
        };
    }
    base
}

pub fn category_chip<'a, Message: Clone + 'a>(label: &'a str) -> Element<'a, Message> {
    container(text(label).size(12).color(ACCENT))
        .padding([4, 8])
        .style(|_| container::Style {
            background: Some(Background::Color(color_hex(0x24, 0x32, 0x10))),
            border: Border {
                color: ACCENT_DEEP,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        })
        .into()
}