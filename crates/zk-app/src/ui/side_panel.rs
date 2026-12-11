//! Left panel: device list and quick actions for each device.

use std::sync::atomic::Ordering;

use eframe::egui;

use crate::i18n;
use crate::state::{AppState, Tab};
use crate::theme;

/// Draw the device panel.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.t();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(i18n::fmt(s.devices_header, &app.devices.len().to_string()))
                .strong(),
        );
        if !app.devices.is_empty() && ui.small_button(s.btn_clear_devices).clicked() {
            app.clear_devices();
        }
    });
    ui.label(
        egui::RichText::new(i18n::fmt(s.side_local_ip, &app.local_ip))
            .small()
            .weak(),
    );
    ui.label(
        egui::RichText::new(i18n::fmt(
            s.side_data_dir,
            &app.data_dir.display().to_string(),
        ))
        .small()
        .weak(),
    );
    ui.separator();

    let keys = app.device_keys();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if keys.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(s.no_devices).weak());
                ui.label(egui::RichText::new(s.no_devices_hint).small().weak());
            }
            for ip in &keys {
                card(app, ui, ip);
                ui.add_space(4.0);
            }
        });
}

fn card(app: &mut AppState, ui: &mut egui::Ui, ip: &str) {
    let Some(info) = app.devices.get(ip).cloned() else {
        return;
    };
    let s = app.t();
    let tracing = app.is_tracing(ip);
    let probe_busy = app.probe_busy.contains(ip);
    let hist_busy = app.hist_busy.contains(ip);
    let trace_info = app.traces.get(ip).map(|runtime| {
        (
            runtime.state,
            runtime.stop.load(Ordering::SeqCst),
            runtime.punches,
        )
    });
    let is_filter = app.filter_device.as_deref() == Some(ip);
    let is_selected = app.selected.as_deref() == Some(ip);
    let cached = app.record_counts.get(ip).copied().unwrap_or(0);

    let title = if info.name.trim().is_empty() {
        info.ip.clone()
    } else {
        format!("{} ({})", info.name, info.ip)
    };
    let protocol = if info.udp { s.proto_udp } else { s.proto_tcp };
    let serial = if info.serial.is_empty() {
        "-"
    } else {
        info.serial.as_str()
    };
    let firmware = if info.firmware.is_empty() {
        "-"
    } else {
        info.firmware.as_str()
    };
    let last_seen = if info.last_seen.is_empty() {
        "-"
    } else {
        info.last_seen.as_str()
    };

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("●").color(theme::online_color(info.online)));
            if ui
                .selectable_label(is_selected, egui::RichText::new(&title).strong())
                .clicked()
            {
                app.selected = if is_selected {
                    None
                } else {
                    Some(ip.to_string())
                };
            }
            if let Some((state, _, punches)) = trace_info {
                if state.is_running() {
                    ui.label(
                        egui::RichText::new(format!("{} ({punches})", app.live_state_label(state)))
                            .small()
                            .color(theme::live_state_color(state)),
                    );
                }
            }
        });

        ui.label(
            egui::RichText::new(i18n::fmt_all(
                s.card_meta,
                &[&info.key(), protocol, serial, firmware],
            ))
            .small()
            .weak(),
        );
        ui.label(
            egui::RichText::new(i18n::fmt_all(
                s.card_counts,
                &[
                    &info.users.to_string(),
                    &info.records.to_string(),
                    &cached.to_string(),
                ],
            ))
            .small()
            .weak(),
        );
        ui.label(
            egui::RichText::new(i18n::fmt(s.card_seen, last_seen))
                .small()
                .weak(),
        );

        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !probe_busy,
                    egui::Button::new(egui::RichText::new(s.btn_info).small()),
                )
                .clicked()
            {
                app.probe_device(ip);
            }
            let can_fetch = !hist_busy && !tracing;
            if ui
                .add_enabled(
                    can_fetch,
                    egui::Button::new(egui::RichText::new(s.btn_fetch).small()),
                )
                .clicked()
            {
                app.fetch_history(ip);
            }
            match trace_info {
                Some((_, stopping, _)) if tracing => {
                    if ui
                        .add_enabled(
                            !stopping,
                            egui::Button::new(egui::RichText::new(s.btn_stop_trace).small()),
                        )
                        .clicked()
                    {
                        app.stop_trace(ip);
                    }
                }
                _ => {
                    if ui
                        .add_enabled(
                            !hist_busy,
                            egui::Button::new(egui::RichText::new(s.btn_trace).small()),
                        )
                        .clicked()
                    {
                        app.start_trace(ip);
                    }
                }
            }
            if ui
                .selectable_label(is_filter, egui::RichText::new(s.btn_filter).small())
                .clicked()
            {
                app.set_device_filter(if is_filter {
                    None
                } else {
                    Some(ip.to_string())
                });
                app.tab = Tab::Attendance;
            }
        });
    });
}
