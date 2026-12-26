//! Overview page: live counters, recent punches and device reachability.

use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};

use super::icons::Icon;
use super::widgets;
use crate::state::{AppState, Page};
use crate::theme;

/// Draw the overview page.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let mut refresh = false;
    widgets::page_header_with_icon(
        ui,
        Icon::Dashboard,
        s.get("navOverview"),
        s.get("overviewSub"),
        |ui| {
            if widgets::default_button(ui, Some(Icon::Refresh), s.get("refresh"), true).clicked() {
                refresh = true;
            }
        },
    );
    if refresh {
        app.load_page(Page::Overview);
    }

    if let Some(err) = &app.overview.error {
        widgets::error_banner(ui, err);
        ui.add_space(10.0);
    }
    if app.overview.loading && app.overview.data.is_none() {
        widgets::loading_row(ui, s.get("loading"));
        return;
    }
    let Some(data) = &app.overview.data else {
        widgets::empty_state(ui, s.get("noData"));
        return;
    };

    let stats = &data.stats;
    let offline = (stats.devices_total - stats.devices_online).max(0);
    let devices_sub = if offline == 0 {
        s.get("statDevicesAllOnline").to_string()
    } else {
        s.tf("statDevicesOffline", &[("n", &offline.to_string())])
    };
    let devices_sub_color = if offline == 0 {
        theme::SUCCESS
    } else {
        theme::DANGER
    };

    let avail = ui.available_width();
    let gap = 14.0_f32;
    let cols = if avail >= 920.0 {
        4.0
    } else if avail >= 560.0 {
        2.0
    } else {
        1.0
    };
    let tile_w = ((avail - gap * (cols - 1.0)) / cols).floor().max(180.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        widgets::stat_tile(
            ui,
            tile_w,
            Icon::Desktop,
            s.get("devicesOnline"),
            format!("{} / {}", stats.devices_online, stats.devices_total),
            &devices_sub,
            theme::PRIMARY,
            devices_sub_color,
        );
        widgets::stat_tile(
            ui,
            tile_w,
            Icon::Users,
            s.get("employeesTotal"),
            stats.employees_total.to_string(),
            s.get("statEmployeesSub"),
            theme::PURPLE,
            theme::muted(ui),
        );
        widgets::stat_tile(
            ui,
            tile_w,
            Icon::Calendar,
            s.get("punchesToday"),
            stats.punches_today.to_string(),
            s.get("statTodaySub"),
            theme::SUCCESS,
            theme::muted(ui),
        );
        widgets::stat_tile(
            ui,
            tile_w,
            Icon::Clock,
            s.get("punchesMonth"),
            stats.punches_this_month.to_string(),
            s.get("statMonthSub"),
            theme::CYAN,
            theme::muted(ui),
        );
    });
    ui.add_space(6.0);
    ui.label(
        RichText::new(s.get("overviewHint"))
            .size(theme::FONT_XS)
            .color(theme::muted(ui)),
    );
    ui.add_space(14.0);

    widgets::titled_card_with_icon(ui, Some(Icon::Clock), s.get("recentPunches"), |ui| {
        if data.recent_punches.is_empty() {
            widgets::empty_state(ui, s.get("noData"));
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "overview_recent_scroll", 720.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(156.0).at_least(120.0))
                .column(Column::initial(120.0).at_least(90.0))
                .column(Column::initial(180.0).at_least(110.0))
                .column(Column::initial(172.0).at_least(140.0))
                .column(Column::remainder().at_least(86.0))
                .header(head_h, |mut header| {
                    for key in [
                        "colDevice",
                        "colUserId",
                        "colEmployee",
                        "colTime",
                        "colSource",
                    ] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, data.recent_punches.len(), |mut row| {
                        let record = &data.recent_punches[row.index()];
                        row.col(|ui| {
                            ui.add_space(8.0);
                            widgets::code_pill(
                                ui,
                                &format!("{}:{}", record.device_ip, record.device_port),
                            );
                        });
                        row.col(|ui| {
                            widgets::code_pill(ui, &record.user_id_on_device);
                        });
                        row.col(|ui| {
                            ui.label(
                                RichText::new(widgets::optional(record.user_name.as_deref()))
                                    .size(theme::FONT_SM),
                            );
                        });
                        row.col(|ui| {
                            ui.monospace(&record.timestamp);
                        });
                        row.col(|ui| {
                            widgets::source_badge(ui, &record.source);
                        });
                    });
                });
        });
    });

    ui.add_space(14.0);
    widgets::titled_card_with_icon(ui, Some(Icon::Desktop), s.get("deviceStatus"), |ui| {
        if data.devices.is_empty() {
            widgets::empty_state(ui, s.get("noData"));
            return;
        }
        for (index, device) in data.devices.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            ui.horizontal(|ui| {
                ui.set_min_width(ui.available_width());
                ui.allocate_ui(egui::vec2(96.0, 26.0), |ui| {
                    widgets::device_status_badge(ui, device.status, s);
                });
                let name = device
                    .name
                    .as_deref()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or("—");
                ui.label(RichText::new(name).size(theme::FONT_SM));
                widgets::code_pill(ui, &format!("{}:{}", device.ip, device.port));
                if let Some(model) = &device.model {
                    ui.label(
                        RichText::new(model)
                            .color(theme::muted(ui))
                            .size(theme::FONT_SM),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            s.get("colLastSeen"),
                            crate::state::format_timestamp(&device.last_seen)
                        ))
                        .size(theme::FONT_XS)
                        .color(theme::muted(ui)),
                    );
                });
            });
        }
    });
}
