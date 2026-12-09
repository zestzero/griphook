//! Dark + lime tokens, WCAG-oriented contrast, resizable splitter. See DESIGN.md.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Frame, Margin, RichText, Sense, Shadow, Stroke, Theme,
    Ui, Vec2,
};

// Surfaces
pub const PAGE: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
pub const SURFACE: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x1E);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);

/// Non-text UI / component borders: ≥ ~3:1 vs adjacent surfaces (WCAG 1.4.11).
pub const BORDER: Color32 = Color32::from_rgb(0x78, 0x78, 0x78);
/// Stronger separator (splitter track).
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);

/// Primary text ≥ 4.5:1 on PAGE/SURFACE.
pub const INK: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF5);
/// Secondary text ≥ 4.5:1 on SURFACE (`#B8B8B8` on `#1E1E1E`).
pub const INK_MUTED: Color32 = Color32::from_rgb(0xB8, 0xB8, 0xB8);

pub const ACCENT: Color32 = Color32::from_rgb(0xC8, 0xF0, 0x42);
pub const ACCENT_DEEP: Color32 = Color32::from_rgb(0xA8, 0xD1, 0x2A);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
/// Focus ring (WCAG 2.4.7 / 2.4.13): high contrast on dark chrome.
pub const FOCUS: Color32 = Color32::from_rgb(0xFF, 0xF5, 0x9D);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x6B);
pub const WARN: Color32 = Color32::from_rgb(0xE6, 0xC2, 0x3A);

/// WCAG 2.2 target size floor (CSS px ≈ points here).
pub const MIN_TARGET: f32 = 24.0;
pub const CTRL_HEIGHT: f32 = 32.0;
pub const SPLITTER_HIT: f32 = 10.0;

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(Theme::Dark)).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.window_fill = SURFACE_RAISED;
    style.visuals.panel_fill = PAGE;
    style.visuals.extreme_bg_color = SURFACE;
    style.visuals.faint_bg_color = SURFACE;
    style.visuals.window_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.noninteractive.bg_fill = SURFACE;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.widgets.inactive.bg_fill = SURFACE_RAISED;
    style.visuals.widgets.inactive.weak_bg_fill = SURFACE_RAISED;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x36, 0x36, 0x36);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x36, 0x36, 0x36);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.5, FOCUS);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, INK);
    style.visuals.widgets.active.bg_fill = ACCENT;
    style.visuals.widgets.active.weak_bg_fill = ACCENT;
    style.visuals.widgets.active.bg_stroke = Stroke::new(2.0, FOCUS);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, ON_ACCENT);
    style.visuals.widgets.open.bg_stroke = Stroke::new(1.5, ACCENT);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0xC8, 0xF0, 0x42, 70);
    style.visuals.selection.stroke = Stroke::new(2.0, ACCENT);
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.override_text_color = Some(INK);
    // TextEdit / fields
    style.visuals.text_cursor.stroke = Stroke::new(2.0, ACCENT);
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.spacing.interact_size = Vec2::new(MIN_TARGET, CTRL_HEIGHT);
    style.interaction.resize_grab_radius_side = 8.0;
    style.interaction.resize_grab_radius_corner = 12.0;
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
    Frame::new()
        .fill(PAGE)
        .inner_margin(Margin::symmetric(12, 10))
}

pub fn top_bar_frame() -> Frame {
    Frame::new()
        .fill(Color32::TRANSPARENT)
        .inner_margin(Margin::symmetric(4, 4))
}

pub const NAV_WIDTH: f32 = 220.0;

pub fn nav_pane_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(14))
}

pub fn list_pane_frame() -> Frame {
    Frame::new()
        .fill(Color32::TRANSPARENT)
        .inner_margin(Margin::symmetric(8, 4))
}

pub fn detail_pane_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(16))
        // Slightly tighter so form controls fit on typical detail widths.
        .inner_margin(Margin::same(16))
}

/// Constrain children to the pane width so TextEdit cannot grow the layout.
pub fn column(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let w = ui.available_width().min(ui.max_rect().width()).max(24.0);
    ui.set_width(w);
    ui.set_max_width(w);
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_max_width(w);
        ui.set_min_width(w.min(ui.available_width()));
        add_contents(ui);
    });
}


/// Text nav row (vault / category). Selected uses lime fill + on_accent text.
#[must_use]
pub fn nav_row(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let (fill, fg, stroke) = if selected {
        (ACCENT, ON_ACCENT, Stroke::new(1.5, ACCENT_DEEP))
    } else {
        (Color32::TRANSPARENT, INK, Stroke::new(1.0, Color32::TRANSPARENT))
    };
    let text = if selected {
        RichText::new(label).strong().color(fg)
    } else {
        RichText::new(label).color(INK_MUTED)
    };
    ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(0.0, CTRL_HEIGHT)),
    )
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(Color32::TRANSPARENT)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 10))
}

pub fn card_selected_frame() -> Frame {
    Frame::new()
        .fill(ACCENT)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 10))
}

/// Flat field block: width locked to parent so children cannot expand the pane.
pub fn field_block(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let w = ui.available_width().min(ui.max_rect().width()).max(24.0);
    ui.allocate_ui_with_layout(
        Vec2::new(w, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_min_width(w);
            ui.set_max_width(w);
            add_contents(ui);
        },
    );
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(10.0);
}

/// Max width for form inputs: 80% of the parent’s usable width.
#[must_use]
pub fn field_edit_width(ui: &Ui) -> f32 {
    let parent = ui.available_width().min(ui.max_rect().width());
    (parent * 0.8).clamp(24.0, parent.max(24.0))
}

/// Run `add` inside a UI whose width is hard-capped (TextEdit cannot grow past it).
pub fn with_field_width(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let w = field_edit_width(ui);
    ui.allocate_ui_with_layout(
        Vec2::new(w, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_min_width(w);
            ui.set_max_width(w);
            ui.set_width(w);
            add(ui);
        },
    );
}

/// Single-line edit hard-capped at 80% of parent width.
#[must_use]
pub fn text_field(ui: &mut Ui, value: &mut String, hint: &str) -> egui::Response {
    let w = field_edit_width(ui);
    ui.allocate_ui_with_layout(
        Vec2::new(w, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_min_width(w);
            ui.set_max_width(w);
            ui.set_width(w);
            ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(hint)
                    .desired_width(w)
                    .clip_text(true)
                    .margin(egui::Margin::symmetric(10, 8)),
            )
        },
    )
    .inner
}

pub fn nested_frame() -> Frame {
    Frame::new()
        .fill(SURFACE_RAISED)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .stroke(Stroke::new(1.0, BORDER))
}

pub fn category_chip(ui: &mut Ui, label: &str) {
    Frame::new()
        .fill(Color32::from_rgb(0x24, 0x32, 0x10))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 4))
        .stroke(Stroke::new(1.0, ACCENT_DEEP))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(12.0).strong().color(ACCENT));
        });
}




pub fn auth_card_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(20))
        .stroke(Stroke::new(1.5, BORDER))
        .shadow(Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(100),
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
    RichText::new(text).size(13.0).color(INK_MUTED)
}

pub fn error_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.0).color(DANGER)
}

pub fn warn_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.0).color(WARN)
}

#[must_use]
pub fn primary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(ON_ACCENT))
            .fill(ACCENT)
            .stroke(Stroke::new(1.0, ACCENT_DEEP))
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(MIN_TARGET, CTRL_HEIGHT)),
    )
}

#[must_use]
pub fn secondary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(INK))
            .fill(SURFACE_RAISED)
            .stroke(Stroke::new(1.5, BORDER))
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(MIN_TARGET, CTRL_HEIGHT)),
    )
}

#[must_use]
pub fn danger_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(INK))
            .fill(DANGER)
            .stroke(Stroke::new(1.0, Color32::from_rgb(0xC0, 0x40, 0x40)))
            .corner_radius(CornerRadius::same(10))
            .min_size(Vec2::new(MIN_TARGET, CTRL_HEIGHT)),
    )
}

#[must_use]
pub fn ghost_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(INK))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(MIN_TARGET, CTRL_HEIGHT)),
    )
}

pub fn list_row(ui: &mut Ui, selected: bool, title: &str, subtitle: &str) -> egui::Response {
    let frame = if selected {
        card_selected_frame()
    } else {
        card_frame()
    };
    let (title_c, sub_c) = if selected {
        (ON_ACCENT, Color32::from_rgb(0x2A, 0x3A, 0x12))
    } else {
        (INK, INK_MUTED)
    };
    let inner = frame.show(ui, |ui| {
        let inner_w = ui.available_width();
        ui.set_max_width(inner_w);
        ui.set_min_height(MIN_TARGET);
        ui.label(RichText::new(title).size(14.0).strong().color(title_c));
        ui.label(RichText::new(subtitle).size(12.0).color(sub_c));
    });
    let id = ui.scope_id().with("list_row").with(title).with(subtitle);
    let response = ui.interact(inner.response.rect, id, Sense::click());
    if response.hovered() && !selected {
        ui.painter().rect_stroke(
            inner.response.rect,
            CornerRadius::same(12),
            Stroke::new(1.5, FOCUS),
            egui::StrokeKind::Outside,
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            inner.response.rect,
            CornerRadius::same(12),
            Stroke::new(2.0, FOCUS),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// Full-width primary CTA (nav bottom "New item").
#[must_use]
pub fn primary_button_wide(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(ON_ACCENT))
            .fill(ACCENT)
            .stroke(Stroke::new(1.0, ACCENT_DEEP))
            .corner_radius(CornerRadius::same(12))
            .min_size(Vec2::new(ui.available_width(), CTRL_HEIGHT + 4.0)),
    )
}

/// Vertical drag handle between list and detail. Updates `width` (list pane width).
pub fn v_splitter(ui: &mut Ui, width: &mut f32, min_w: f32, max_w: f32) -> egui::Response {
    let height = ui.available_height().max(MIN_TARGET);
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(SPLITTER_HIT, height), Sense::click_and_drag());

    let line_x = rect.center().x;
    let stroke = if response.dragged() || response.hovered() {
        Stroke::new(3.0, FOCUS)
    } else {
        Stroke::new(2.0, BORDER_STRONG)
    };
    ui.painter().vline(line_x, rect.y_range(), stroke);
    // Grip dots for affordance
    let mid_y = rect.center().y;
    for dy in [-10.0_f32, 0.0, 10.0] {
        ui.painter().circle_filled(
            egui::pos2(line_x, mid_y + dy),
            2.0,
            if response.hovered() || response.dragged() {
                FOCUS
            } else {
                BORDER_STRONG
            },
        );
    }

    if response.dragged() {
        *width = (*width + response.drag_delta().x).clamp(min_w, max_w);
        response = response.on_hover_cursor(CursorIcon::ResizeHorizontal);
    } else {
        response = response.on_hover_cursor(CursorIcon::ResizeHorizontal);
    }
    response.on_hover_text("Drag to resize panes")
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
