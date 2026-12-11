//! Devices tab: details of the selected device and the list table.

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use super::{header_height, row_height};
use crate::i18n;
use crate::state::AppState;

/// Draw the devices tab.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    detail(app, ui);

    let devices: Vec<_> = app.devices.values().cloned().collect();
    let s = app.t();
    if devices.is_empty() {
        ui.add_space(10.0);
        ui.label(egui::RichText::new(s.devices_empty).weak());
        return;
    }

    let row_h = row_height(ui);
    let head_h = header_height(ui);
    let mut action: Option<(String, u8)> = None;

    TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::initial(115.0).at_least(90.0))
        .column(Column::initial(150.0).at_least(90.0))
        .column(Column::initial(120.0).at_least(80.0))
        .column(Column::initial(150.0).at_least(90.0))
        .column(Column::initial(55.0).at_least(40.0))
        .column(Column::initial(70.0).at_least(45.0))
        .column(Column::initial(140.0).at_least(90.0))
        .column(Column::remainder().at_least(160.0))
        .header(head_h, |mut header| {
            for title in [
                s.col_ip,
                s.col_name,
                s.col_serial,
                s.col_firmware,
                s.col_users,
                s.col_records,
                s.col_updated,
                s.col_actions,
            ] {
                header.col(|ui| {
                    ui.strong(title);
                });
            }
        })
        .body(|mut body| {
            for info in &devices {
                body.row(row_h, |mut row| {
                    row.col(|ui| {
                        ui.monospace(&info.ip);
                    });
                    row.col(|ui| {
                        ui.label(if info.name.is_empty() {
                            "-"
                        } else {
                            info.name.as_str()
                        });
                    });
                    row.col(|ui| {
                        ui.label(if info.serial.is_empty() {
                            "-"
                        } else {
                            info.serial.as_str()
                        });
                    });
                    row.col(|ui| {
                        ui.label(if info.firmware.is_empty() {
                            "-"
                        } else {
                            info.firmware.as_str()
                        });
                    });
                    row.col(|ui| {
                        ui.label(info.users.to_string());
                    });
                    row.col(|ui| {
                        ui.label(info.records.to_string());
                    });
                    row.col(|ui| {
                        ui.label(if info.last_seen.is_empty() {
                            "-"
                        } else {
                            info.last_seen.as_str()
                        });
                    });
                    row.col(|ui| {
                        ui.horizontal(|ui| {
                            if ui.small_button(s.btn_info).clicked() {
                                action = Some((info.ip.clone(), 0));
                            }
                            if ui.small_button(s.btn_fetch).clicked() {
                                action = Some((info.ip.clone(), 1));
                            }
                            if ui.small_button(s.btn_trace).clicked() {
                                action = Some((info.ip.clone(), 2));
                            }
                        });
                    });
                });
            }
        });

    if let Some((ip, kind)) = action {
        match kind {
            0 => app.probe_device(&ip),
            1 => app.fetch_history(&ip),
            _ => app.start_trace(&ip),
        }
    }
}

fn detail(app: &mut AppState, ui: &mut egui::Ui) {
    let Some(selected) = app.selected.clone() else {
        return;
    };
    let Some(info) = app.devices.get(&selected).cloned() else {
        return;
    };
    let s = app.t();
    let known = app
        .user_names
        .get(&selected)
        .map(|map| map.len())
        .unwrap_or(0);
    let dash = |value: &str| -> String {
        if value.trim().is_empty() {
            "-".to_string()
        } else {
            value.to_string()
        }
    };
    let protocol = if info.udp { s.proto_udp } else { s.proto_tcp }.to_string();
    let rows: Vec<(&str, String)> = vec![
        (s.field_ip, info.key()),
        (s.field_protocol, protocol),
        (s.field_name, dash(&info.name)),
        (s.field_serial, dash(&info.serial)),
        (s.field_firmware, dash(&info.firmware)),
        (s.field_platform, dash(&info.platform)),
        (s.field_mac, dash(&info.mac)),
        (s.field_device_time, dash(&info.device_time)),
        (s.field_users, info.users.to_string()),
        (s.field_records, info.records.to_string()),
        (s.field_fingers, info.fingers.to_string()),
        (s.field_faces, info.faces.to_string()),
        (s.field_known, known.to_string()),
        (s.field_first_seen, dash(&info.first_seen)),
        (s.field_last_seen, dash(&info.last_seen)),
    ];

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            egui::RichText::new(i18n::fmt(s.detail_title, &info.ip))
                .strong(),
        );
        egui::Grid::new("chi_tiet_thiet_bi")
            .num_columns(2)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                for (label, value) in rows {
                    ui.label(egui::RichText::new(label).weak());
                    ui.monospace(value);
                    ui.end_row();
                }
            });
    });
    ui.add_space(6.0);
}
