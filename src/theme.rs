//! Dark + lime tokens and egui helpers. See DESIGN.md.

use eframe::egui::{
    self, Color32, CornerRadius, Frame, Margin, RichText, Sense, Shadow, Stroke, Theme, Ui, Vec2,
};

pub const PAGE: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const SURFACE: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1C);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
pub const BORDER: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);
pub const INK: Color32 = Color32::from_rgb(0xF0, 0xF0, 0xF0);
pub const INK_MUTED: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x8A);
pub const ACCENT: Color32 = Color32::from_rgb(0xC8, 0xF0, 0x42);
pub const ACCENT_DEEP: Color32 = Color32::from_rgb(0x9B, 0xC4, 0x1A);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const DANGER: Color32 = Color32::from_rgb(0xE2, 0x4A, 0x4A);
pub const WARN: Color32 = Color32::from_rgb(0xC9, 0xA2, 0x27);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(Theme::Dark)).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.window_fill = SURFACE_RAISED;
    style.visuals.panel_fill = PAGE;
    style.visuals.extreme_bg_color = SURFACE;
    style.visuals.faint_bg_color = SURFACE;
    style.visuals.widgets.noninteractive.bg_fill = SURFACE;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.widgets.inactive.bg_fill = SURFACE_RAISED;
    style.visuals.widgets.inactive.weak_bg_fill = SURFACE_RAISED;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x30, 0x30, 0x30);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x30, 0x30, 0x30);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.widgets.active.bg_fill = ACCENT;
    style.visuals.widgets.active.weak_bg_fill = ACCENT;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, ON_ACCENT);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0xC8, 0xF0, 0x42, 60);
    style.visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    style.visuals.override_text_color = Some(INK);
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.visuals.window_corner_radius = CornerRadius::same(12);
    style.visuals.menu_corner_radius = CornerRadius::same(10);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(10);
    style.visuals.widgets.open.corner_radius = CornerRadius::same(10);
    ctx.set_theme(Theme::Dark);
    ctx.set_style_of(Theme::Dark, style);
}

pub fn page_frame() -> Frame {
    Frame::new().fill(PAGE).inner_margin(Margin::ZERO)
}

pub fn top_bar_frame() -> Frame {
    Frame::new()
        .fill(SURFACE_RAISED)
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(Margin::symmetric(14, 10))
}

pub fn list_pane_frame() -> Frame {
    Frame::new()
        .fill(PAGE)
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(Margin::same(12))
}

pub fn detail_pane_frame() -> Frame {
    Frame::new()
        .fill(PAGE)
        .inner_margin(Margin::same(16))
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .stroke(Stroke::new(1.0, BORDER))
}

pub fn card_selected_frame() -> Frame {
    Frame::new()
        .fill(Color32::from_rgb(0x1F, 0x2A, 0x0A))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .stroke(Stroke::new(1.0, ACCENT))
}

pub fn nested_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .stroke(Stroke::new(1.0, BORDER))
}

pub fn auth_card_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(20))
        .stroke(Stroke::new(1.0, BORDER))
        .shadow(Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(80),
        })
}

pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text).size(18.0).strong().color(INK)
}

pub fn section(text: impl Into<String>) -> RichText {
    RichText::new(text).size(15.0).strong().color(INK)
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.0).color(INK)
}

pub fn meta(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(INK_MUTED)
}

pub fn error_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(DANGER)
}

pub fn warn_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(WARN)
}

#[must_use]
pub fn primary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(ON_ACCENT))
            .fill(ACCENT)
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

#[must_use]
pub fn secondary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(INK))
            .fill(SURFACE_RAISED)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

#[must_use]
pub fn danger_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(INK))
            .fill(DANGER)
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

#[must_use]
pub fn ghost_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(INK_MUTED))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8)),
    )
}

#[must_use]
pub fn tab_chip(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let (fill, fg, stroke) = if selected {
        (ACCENT, ON_ACCENT, Stroke::NONE)
    } else {
        (Color32::TRANSPARENT, INK_MUTED, Stroke::new(1.0, BORDER))
    };
    let text = if selected {
        RichText::new(label).strong().color(fg)
    } else {
        RichText::new(label).color(fg)
    };
    let mut btn = egui::Button::new(text)
        .fill(fill)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(0.0, 30.0));
    if stroke != Stroke::NONE {
        btn = btn.stroke(stroke);
    }
    ui.add(btn)
}

pub fn list_row(ui: &mut Ui, selected: bool, title: &str, subtitle: &str) -> egui::Response {
    let frame = if selected {
        card_selected_frame()
    } else {
        card_frame()
    };
    let inner = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(title).size(14.0).strong().color(INK));
        ui.label(meta(subtitle));
    });
    let id = ui.scope_id().with("list_row").with(title).with(subtitle);
    ui.interact(inner.response.rect, id, Sense::click())
}

pub fn auth_shell(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    page_frame().show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.18).max(24.0));
            auth_card_frame().show(ui, |ui| {
                ui.set_width(400.0);
                add_contents(ui);
            });
        });
    });
}
