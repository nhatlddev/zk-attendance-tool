//! Attendance log tab: filters and data table.

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use super::{header_height, row_height};
use crate::i18n;
use crate::state::{AppState, SourceFilter};
use crate::theme;

/// Draw the attendance log tab.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    filters(app, ui);
    ui.separator();

    if app.view.is_empty() {
        ui.add_space(10.0);
        ui.label(egui::RichText::new(app.t().attendance_empty).weak());
        return;
    }

    let language = app.settings.language;
    let s = i18n::strings(language);
    let view = &app.view;
    let records = &app.records;
    let names = &app.user_names;
    let row_h = row_height(ui);
    let head_h = header_height(ui);

    TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::initial(110.0).at_least(90.0))
        .column(Column::initial(95.0).at_least(70.0))
        .column(Column::initial(180.0).at_least(110.0))
        .column(Column::initial(150.0).at_least(130.0))
        .column(Column::initial(100.0).at_least(70.0))
        .column(Column::initial(75.0).at_least(55.0))
        .column(Column::remainder().at_least(80.0))
        .header(head_h, |mut header| {
            for title in [
                s.col_device,
                s.col_user_id,
                s.col_user_name,
                s.col_time,
                s.col_punch,
                s.col_verify,
                s.col_source,
            ] {
                header.col(|ui| {
                    ui.strong(title);
                });
            }
        })
        .body(|body| {
            body.rows(row_h, view.len(), |mut row| {
                let index = row.index();
                let Some(&record_index) = view.get(index) else {
                    return;
                };
                let Some(record) = records.get(record_index) else {
                    return;
                };
                let name = if record.user_name.trim().is_empty() {
                    names
                        .get(&record.device)
                        .and_then(|map| map.get(&record.user_id))
                        .cloned()
                        .unwrap_or_default()
                } else {
                    record.user_name.clone()
                };

                row.col(|ui| {
                    ui.monospace(&record.device);
                });
                row.col(|ui| {
                    ui.label(&record.user_id);
                });
                row.col(|ui| {
                    ui.label(name);
                });
                row.col(|ui| {
                    ui.monospace(&record.timestamp);
                });
                row.col(|ui| {
                    ui.label(i18n::punch_label(language, record.punch));
                });
                row.col(|ui| {
                    ui.label(record.status.to_string());
                });
                row.col(|ui| {
                    ui.label(
                        egui::RichText::new(i18n::source_label(language, record.source))
                            .color(theme::source_color(record.source)),
                    );
                });
            });
        });
}

fn filters(app: &mut AppState, ui: &mut egui::Ui) {
    let before = (
        app.filter_text.clone(),
        app.filter_device.clone(),
        app.filter_from.clone(),
        app.filter_to.clone(),
        app.filter_source,
    );
    let s = app.t();

    ui.horizontal_wrapped(|ui| {
        ui.label(s.label_search);
        ui.add(
            egui::TextEdit::singleline(&mut app.filter_text)
                .hint_text(s.search_hint)
                .desired_width(170.0),
        );
        ui.label(s.label_device);
        let mut device = app.filter_device.clone();
        let selected_text = device.clone().unwrap_or_else(|| s.option_all.to_string());
        egui::ComboBox::from_id_salt("loc_thiet_bi")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut device, None, s.option_all);
                for ip in app.devices.keys() {
                    ui.selectable_value(&mut device, Some(ip.clone()), ip);
                }
            });
        app.filter_device = device;

        ui.label(s.label_from);
        ui.add(
            egui::TextEdit::singleline(&mut app.filter_from)
                .hint_text(s.date_hint)
                .desired_width(100.0),
        );
        ui.label(s.label_to);
        ui.add(
            egui::TextEdit::singleline(&mut app.filter_to)
                .hint_text(s.date_hint)
                .desired_width(100.0),
        );
        ui.label(s.label_source);
        egui::ComboBox::from_id_salt("loc_nguon")
            .selected_text(match app.filter_source {
                SourceFilter::All => s.option_all,
                SourceFilter::History => s.source_history,
                SourceFilter::Live => s.source_live,
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.filter_source, SourceFilter::All, s.option_all);
                ui.selectable_value(
                    &mut app.filter_source,
                    SourceFilter::History,
                    s.source_history,
                );
                ui.selectable_value(&mut app.filter_source, SourceFilter::Live, s.source_live);
            });
    });

    let after = (
        app.filter_text.clone(),
        app.filter_device.clone(),
        app.filter_from.clone(),
        app.filter_to.clone(),
        app.filter_source,
    );
    if before != after {
        app.refresh_view();
    }

    ui.horizontal_wrapped(|ui| {
        ui.label(i18n::fmt_all(
            s.records_count,
            &[&app.view.len().to_string(), &app.records.len().to_string()],
        ));
        if ui.button(s.btn_export_csv).clicked() {
            app.export_csv();
        }
        if ui.button(s.btn_reset_filters).clicked() {
            app.reset_filters();
        }
        ui.label(egui::RichText::new(s.verify_hint).small().weak());
    });
}
