//! Log tab: filters and log console (auto-translated to the selected language).

use eframe::egui;

use crate::i18n;
use crate::state::AppState;
use crate::theme;
use zk_core::LogLevel;

/// Draw the log tab.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.t();
    ui.horizontal_wrapped(|ui| {
        ui.label(s.label_level);
        let mut level = app.log_level_filter;
        let level_text = match level {
            None => s.option_all,
            Some(LogLevel::Trace) => "TRACE",
            Some(LogLevel::Info) => "INFO",
            Some(LogLevel::Warn) => "WARN",
            Some(LogLevel::Error) => "ERROR",
        };
        let mut new_level = level;
        egui::ComboBox::from_id_salt("loc_muc_nhat_ky")
            .selected_text(level_text)
            .show_ui(ui, |ui| {
                if ui.selectable_label(level.is_none(), s.option_all).clicked() {
                    new_level = None;
                }
                for value in [
                    LogLevel::Trace,
                    LogLevel::Info,
                    LogLevel::Warn,
                    LogLevel::Error,
                ] {
                    if ui
                        .selectable_label(level == Some(value), value.label())
                        .clicked()
                    {
                        new_level = Some(value);
                    }
                }
            });
        if new_level != level {
            level = new_level;
        }
        app.log_level_filter = level;

        ui.label(s.label_search_logs);
        ui.add(
            egui::TextEdit::singleline(&mut app.log_search)
                .hint_text(s.search_logs_hint)
                .desired_width(170.0),
        );
        ui.checkbox(&mut app.auto_scroll_logs, s.auto_scroll);
        if ui.button(s.btn_export_logs).clicked() {
            app.export_logs();
        }
        if ui.button(s.btn_clear_logs).clicked() {
            app.clear_logs();
        }
        ui.label(
            egui::RichText::new(i18n::fmt(s.log_count, &app.logs.len().to_string()))
                .small()
                .weak(),
        );
    });
    ui.separator();

    let language = app.settings.language;
    let needle = app.log_search.trim().to_lowercase();
    let level = app.log_level_filter;
    let auto_scroll = app.auto_scroll_logs;
    let logs = &app.logs;

    let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
    if auto_scroll {
        area = area.stick_to_bottom(true);
    }
    area.show(ui, |ui| {
        for entry in logs {
            if let Some(required) = level {
                if entry.level != required {
                    continue;
                }
            }
            let text = i18n::log_text(language, entry.kind, &entry.detail);
            if !needle.is_empty() {
                let haystack = format!("{} {} {}", entry.ts, entry.scope, text).to_lowercase();
                if !haystack.contains(&needle) {
                    continue;
                }
            }
            ui.label(
                egui::RichText::new(format!(
                    "{} [{}] {}: {}",
                    entry.ts,
                    entry.level.label(),
                    entry.scope,
                    text
                ))
                .monospace()
                .color(theme::log_level_color(entry.level)),
            );
        }
    });
}
