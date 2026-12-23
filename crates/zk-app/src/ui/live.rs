//! Realtime trace tab: session states and the list of new punches.

use std::sync::atomic::Ordering;

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use super::{header_height, row_height};
use crate::i18n;
use crate::state::AppState;
use crate::theme;
use zk_core::LiveState;

/// Draw the realtime trace tab.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.t();
    if app.traces.is_empty() {
        ui.label(egui::RichText::new(s.live_none).weak());
    } else {
        let entries: Vec<(String, LiveState, bool, u64, String, String)> = app
            .traces
            .iter()
            .map(|(ip, runtime)| {
                (
                    ip.clone(),
                    runtime.state,
                    runtime.stop.load(Ordering::SeqCst),
                    runtime.punches,
                    runtime.started_at.clone(),
                    runtime.detail.clone(),
                )
            })
            .collect();

        let mut actions: Vec<(String, bool)> = Vec::new();
        for (ip, state, stopping, punches, started, detail) in &entries {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("●").color(theme::live_state_color(*state)));
                ui.monospace(ip);
                ui.label(
                    egui::RichText::new(app.live_state_label(*state))
                        .color(theme::live_state_color(*state)),
                );
                ui.label(
                    egui::RichText::new(i18n::fmt_all(
                        s.live_meta,
                        &[&punches.to_string(), started],
                    ))
                    .small()
                    .weak(),
                );
                if !detail.is_empty() {
                    ui.label(egui::RichText::new(detail).small().weak());
                }
                if state.is_running() {
                    if ui
                        .add_enabled(
                            !stopping,
                            egui::Button::new(egui::RichText::new(s.btn_stop).small()),
                        )
                        .clicked()
                    {
                        actions.push((ip.clone(), true));
                    }
                } else if ui
                    .small_button(egui::RichText::new(s.btn_restart).small())
                    .clicked()
                {
                    actions.push((ip.clone(), false));
                }
            });
        }
        for (ip, stop) in actions {
            if stop {
                app.stop_trace(&ip);
            } else {
                app.start_trace(&ip);
            }
        }
    }

    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(i18n::fmt(
                s.live_feed_title,
                &app.live_feed.len().to_string(),
            ))
            .strong(),
        );
        if ui.button(s.btn_clear_feed).clicked() {
            app.live_feed.clear();
        }
    });
    ui.label(egui::RichText::new(s.live_hint).small().weak());

    if app.live_feed.is_empty() {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(s.live_waiting).weak());
        return;
    }

    let language = app.settings.language;
    let feed = &app.live_feed;
    let names = &app.user_names;
    let row_h = row_height(ui);
    let head_h = header_height(ui);

    TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::initial(150.0).at_least(130.0))
        .column(Column::initial(110.0).at_least(90.0))
        .column(Column::initial(95.0).at_least(70.0))
        .column(Column::initial(190.0).at_least(110.0))
        .column(Column::remainder().at_least(90.0))
        .header(head_h, |mut header| {
            for title in [
                s.col_time,
                s.col_device,
                s.col_user_id,
                s.col_user_name,
                s.col_punch,
            ] {
                header.col(|ui| {
                    ui.strong(title);
                });
            }
        })
        .body(|body| {
            body.rows(row_h, feed.len(), |mut row| {
                let index = row.index();
                let Some(record) = feed.get(index) else {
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
                    ui.monospace(&record.timestamp);
                });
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
                    ui.label(
                        egui::RichText::new(i18n::punch_label(language, record.punch))
                            .color(theme::punch_accent()),
                    );
                });
            });
        });
}
