//! Small shared UI helpers (no secrets out).

use eframe::egui::{self, TextEdit, Ui};

use crate::theme;

pub(super) fn password_edit(ui: &mut Ui, id: impl std::fmt::Debug + std::hash::Hash, value: &mut String) {
    theme::with_field_width(ui, |ui| {
        let w = ui.available_width();
        let output = TextEdit::singleline(value)
            .password(true)
            .desired_width(w)
            .clip_text(true)
            .margin(egui::Margin::symmetric(10, 8))
            .id_source(id)
            .show(ui);
        let mut state = output.state;
        state.clear_undoer();
        state.store(ui.ctx(), output.response.id);
    });
}




pub(super) fn secret_mask() -> egui::RichText {
    egui::RichText::new("••••••••").color(theme::INK_MUTED)
}

pub(super) fn zeroize_string(s: &mut String) {
    use zeroize::Zeroize;
    s.zeroize();
}

/// Clipboard write for non-secret strings only (field refs, not values).
pub(super) fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|_| "Clipboard unavailable".to_string())?;
    cb.set_text(text.to_string())
        .map_err(|_| "Could not write clipboard".to_string())?;
    Ok(())
}
