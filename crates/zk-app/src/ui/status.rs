//! Status bar at the bottom: summary numbers and the latest log line.

use eframe::egui;

use crate::i18n;
use crate::state::AppState;
use crate::theme;

/// Draw the status bar.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.t();
    ui.horizontal(|ui| {
        let active = app
            .traces
            .values()
            .filter(|runtime| runtime.state.is_running())
            .count();
        ui.label(i18n::fmt_all(
            s.status_counts,
            &[
                &app.devices.len().to_string(),
                &app.records.len().to_string(),
                &active.to_string(),
            ],
        ));
        ui.separator();

        let last = app.last_log().map(|entry| {
            (
                entry.level,
                format!(
                    "[{}] {}: {}",
                    entry.level.label(),
                    entry.scope,
                    app.log_text(entry)
                ),
            )
        });
        if let Some((level, text)) = last {
            ui.colored_label(theme::log_level_color(level), text);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button(s.btn_open_dir).clicked() {
                app.open_data_dir();
            }
            if ui.small_button(s.btn_save).clicked() {
                app.save_now();
            }
            if !app.hist_busy.is_empty() {
                ui.label(
                    egui::RichText::new(i18n::fmt(s.saving, &app.records.len().to_string()))
                        .small()
                        .weak(),
                );
            }
        });
    });
}
