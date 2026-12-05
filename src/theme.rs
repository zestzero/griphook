//! Visual tokens and egui helpers (lime dashboard language). See DESIGN.md.

use eframe::egui::{
    self, Color32, CornerRadius, Frame, Margin, RichText, Sense, Shadow, Stroke, Theme, Ui, Vec2,
};

pub const PAGE: Color32 = Color32::from_rgb(0xC8, 0xF0, 0x42);
pub const RAIL: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const RAIL_ICON: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF5);
pub const CANVAS: Color32 = Color32::from_rgb(0xEF, 0xEF, 0xEF);
pub const SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const SURFACE_MUTED: Color32 = Color32::from_rgb(0xF7, 0xF7, 0xF7);
pub const INK: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1A);
pub const INK_MUTED: Color32 = Color32::from_rgb(0x6B, 0x6B, 0x6B);
pub const ACCENT: Color32 = Color32::from_rgb(0xC8, 0xF0, 0x42);
pub const ACCENT_DEEP: Color32 = Color32::from_rgb(0x9B, 0xC4, 0x1A);
pub const DANGER: Color32 = Color32::from_rgb(0xE2, 0x4A, 0x4A);
pub const WARN: Color32 = Color32::from_rgb(0xC9, 0xA2, 0x27);
pub const ON_INVERSE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(Theme::Light)).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.window_fill = SURFACE;
    style.visuals.panel_fill = CANVAS;
    style.visuals.extreme_bg_color = SURFACE_MUTED;
    style.visuals.faint_bg_color = SURFACE_MUTED;
    style.visuals.widgets.inactive.bg_fill = SURFACE_MUTED;
    style.visuals.widgets.inactive.weak_bg_fill = SURFACE_MUTED;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(0xEE, 0xF6, 0xC8);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xEE, 0xF6, 0xC8);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.widgets.active.bg_fill = ACCENT;
    style.visuals.widgets.active.weak_bg_fill = ACCENT;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0xC8, 0xF0, 0x42, 80);
    style.visuals.selection.stroke = Stroke::new(1.0, ACCENT_DEEP);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.override_text_color = Some(INK);
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.visuals.window_corner_radius = CornerRadius::same(16);
    style.visuals.menu_corner_radius = CornerRadius::same(12);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(12);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(12);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(12);
    ctx.set_theme(Theme::Light);
    ctx.set_style_of(Theme::Light, style);
}

pub fn page_frame() -> Frame {
    Frame::new()
        .fill(PAGE)
        .inner_margin(Margin::same(18))
}

pub fn shell_frame() -> Frame {
    Frame::new()
        .fill(CANVAS)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::ZERO)
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(16))
        .shadow(Shadow {
            offset: [0, 4],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(28),
        })
        .stroke(Stroke::new(1.0, Color32::from_black_alpha(12)))
}

pub fn nested_frame() -> Frame {
    Frame::new()
        .fill(SURFACE_MUTED)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
}

pub fn rail_frame() -> Frame {
    Frame::new()
        .fill(RAIL)
        .corner_radius(CornerRadius {
            nw: 20,
            sw: 20,
            ne: 0,
            se: 0,
        })
        .inner_margin(Margin::symmetric(10, 16))
}

pub fn detail_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius {
            nw: 0,
            sw: 0,
            ne: 20,
            se: 20,
        })
        .inner_margin(Margin::same(16))
        .stroke(Stroke::new(1.0, Color32::from_black_alpha(10)))
}

pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text).size(22.0).strong().color(INK)
}

pub fn section(text: impl Into<String>) -> RichText {
    RichText::new(text).size(16.0).strong().color(INK)
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.0).color(INK)
}

pub fn meta(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(INK_MUTED)
}

pub fn metric_value(text: impl Into<String>) -> RichText {
    RichText::new(text).size(22.0).strong().color(INK)
}

pub fn error_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(DANGER)
}

pub fn warn_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(WARN)
}

#[must_use]
pub fn primary_button(ui: &mut Ui, label: &str) -> egui::Response {
    let text = RichText::new(label).strong().color(INK);
    ui.add(
        egui::Button::new(text)
            .fill(ACCENT)
            .corner_radius(CornerRadius::same(12))
            .min_size(Vec2::new(0.0, 36.0)),
    )
}

#[must_use]
pub fn inverse_button(ui: &mut Ui, label: &str) -> egui::Response {
    let text = RichText::new(label).strong().color(ON_INVERSE);
    ui.add(
        egui::Button::new(text)
            .fill(RAIL)
            .corner_radius(CornerRadius::same(12))
            .min_size(Vec2::new(0.0, 36.0)),
    )
}

#[must_use]
pub fn danger_button(ui: &mut Ui, label: &str) -> egui::Response {
    let text = RichText::new(label).strong().color(ON_INVERSE);
    ui.add(
        egui::Button::new(text)
            .fill(DANGER)
            .corner_radius(CornerRadius::same(12))
            .min_size(Vec2::new(0.0, 36.0)),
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
pub fn rail_button(ui: &mut Ui, id: &str, label: &str, selected: bool) -> egui::Response {
    let (bg, fg) = if selected {
        (ACCENT, INK)
    } else {
        (Color32::TRANSPARENT, RAIL_ICON)
    };
    let size = Vec2::new(52.0, 48.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let mut fill = bg;
        if response.hovered() && !selected {
            fill = Color32::from_rgb(0x2A, 0x2A, 0x2A);
        }
        ui.painter()
            .rect_filled(rect, CornerRadius::same(12), fill);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(11.0),
            fg,
        );
    }
    response.on_hover_text(id)
}

pub fn metric_chip(ui: &mut Ui, value: &str, label: &str) {
    card_frame().show(ui, |ui| {
        ui.set_min_width(110.0);
        ui.label(metric_value(value));
        ui.label(meta(label));
    });
}

pub fn list_card(ui: &mut Ui, selected: bool, title: &str, subtitle: &str) -> egui::Response {
    let mut frame = card_frame();
    if selected {
        frame = frame.stroke(Stroke::new(2.0, ACCENT_DEEP));
    }
    let inner = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            if selected {
                let rect = ui.allocate_exact_size(Vec2::new(4.0, 36.0), Sense::hover()).0;
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(2), ACCENT);
                ui.add_space(8.0);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(15.0).strong().color(INK));
                ui.label(meta(subtitle));
            });
        });
    });
    let id = ui.scope_id().with("list_card").with(title).with(subtitle);
    ui.interact(inner.response.rect, id, Sense::click())
}

pub fn auth_shell(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    page_frame().show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.12);
            card_frame().show(ui, |ui| {
                ui.set_width(400.0);
                add_contents(ui);
            });
        });
    });
}
