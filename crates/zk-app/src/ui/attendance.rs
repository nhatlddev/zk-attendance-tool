//! Attendance explorer: records, monthly summary and daily report tabs
//! with calendar date/month pickers and Ant Design underline tabs.

use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};
use zk_store::{MonthlyDayRow, MonthlySummaryRow, StoredAttendance, StoredDevice};

use super::icons::Icon;
use super::widgets;
use crate::backend::Command;
use crate::state::{format_timestamp, AppState, AttendanceTab};
use crate::theme;

/// Draw the attendance page.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let mut refresh = false;
    widgets::page_header_with_icon(
        ui,
        Icon::Calendar,
        s.get("navAttendance"),
        s.get("attendanceSub"),
        |ui| {
            if widgets::default_button(ui, Some(Icon::Refresh), s.get("refresh"), true).clicked() {
                refresh = true;
            }
        },
    );
    if refresh {
        if app.devices.list.is_empty() {
            app.send(Command::RefreshDevices);
        }
        app.load_attendance_tab();
    }

    let mut tab = app.attendance.tab;
    let tab_items = [
        (AttendanceTab::Records, Icon::Audit, s.get("records")),
        (AttendanceTab::Monthly, Icon::Calendar, s.get("monthly")),
        (AttendanceTab::Daily, Icon::Clock, s.get("daily")),
    ];
    if widgets::underline_tabs(ui, &mut tab, &tab_items) {
        app.attendance.tab = tab;
        app.load_attendance_tab();
    }

    match app.attendance.tab {
        AttendanceTab::Records => records_tab(app, ui),
        AttendanceTab::Monthly => monthly_tab(app, ui),
        AttendanceTab::Daily => daily_tab(app, ui),
    }
}

fn device_options(list: &[StoredDevice]) -> Vec<(String, String)> {
    list.iter()
        .map(|device| {
            let label = device
                .name
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .map(|name| format!("{name} ({})", device.ip))
                .unwrap_or_else(|| device.ip.clone());
            (device.ip.clone(), label)
        })
        .collect()
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn device_combo_label(
    selected: &Option<String>,
    options: &[(String, String)],
    all_key: &str,
) -> String {
    match selected {
        None => all_key.to_string(),
        Some(ip) => options
            .iter()
            .find(|(option, _)| option == ip)
            .map(|(_, label)| label.clone())
            .unwrap_or_else(|| ip.clone()),
    }
}

fn record_employee(record: &StoredAttendance) -> String {
    match record.user_name.as_deref() {
        Some(name) if !name.trim().is_empty() => name.to_string(),
        _ => "—".to_string(),
    }
}

fn records_tab(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let options = device_options(&app.devices.list);
    let mut apply = false;
    let mut export_format: Option<&'static str> = None;
    let records_loading = app.attendance.records_loading;
    let export_busy = app.attendance.export_busy;

    widgets::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let state = &mut app.attendance;
        let selected_label = device_combo_label(&state.device, &options, s.get("allDevices"));
        let mut device = state.device.clone();
        ui.horizontal_wrapped(|ui| {
            widgets::form_label(ui, s.get("fromDate"));
            if widgets::date_picker(ui, "att_from", &mut state.from, "YYYY-MM-DD") {
                apply = true;
            }
            widgets::form_label(ui, s.get("toDate"));
            if widgets::date_picker(ui, "att_to", &mut state.to, "YYYY-MM-DD") {
                apply = true;
            }
            widgets::form_label(ui, s.get("device"));
            widgets::combo_box(ui, "att_device", 185.0, selected_label, |ui| {
                ui.selectable_value(&mut device, None, s.get("allDevices"));
                for (ip, label) in &options {
                    ui.selectable_value(&mut device, Some(ip.clone()), label);
                }
            });
            state.device = device;
            widgets::form_label(ui, s.get("search"));
            let search_resp =
                widgets::text_input(ui, &mut state.search, s.get("searchNameId"), 230.0);
            if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply = true;
            }
            if widgets::primary_button(ui, Some(Icon::Search), s.get("apply"), true).clicked() {
                apply = true;
            }
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if widgets::default_button(ui, Some(Icon::Download), s.get("exportCsv"), !export_busy)
                .clicked()
            {
                export_format = Some("csv");
            }
            if widgets::default_button(ui, Some(Icon::Download), s.get("exportExcel"), !export_busy)
                .clicked()
            {
                export_format = Some("xlsx");
            }
            if export_busy {
                ui.spinner();
            }
        });
    });

    if apply {
        app.attendance.page = 1;
        app.refresh_attendance();
    }
    if let Some(format) = export_format {
        start_export(app, format);
    }
    ui.add_space(12.0);

    if let Some(err) = &app.attendance.records_error {
        widgets::error_banner(ui, err);
        ui.add_space(8.0);
    }

    let total = app.attendance.total;
    let mut pager_page = app.attendance.page;
    let mut page_changed = false;
    widgets::titled_card_with_icon(ui, Some(Icon::Audit), s.get("records"), |ui| {
        ui.label(
            RichText::new(s.tf("paginationTotal", &[("total", &total.to_string())]))
                .size(theme::FONT_XS)
                .color(theme::muted(ui)),
        );
        if records_loading {
            widgets::loading_row(ui, s.get("loading"));
        }
        if app.attendance.records.is_empty() {
            if !records_loading {
                widgets::empty_state(ui, s.get("noData"));
            }
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "attendance_records_scroll", 900.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(156.0).at_least(120.0))
                .column(Column::initial(120.0).at_least(90.0))
                .column(Column::initial(180.0).at_least(100.0))
                .column(Column::initial(172.0).at_least(140.0))
                .column(Column::initial(72.0).at_least(56.0))
                .column(Column::initial(72.0).at_least(56.0))
                .column(Column::remainder().at_least(92.0))
                .header(head_h, |mut header| {
                    for key in [
                        "colDevice",
                        "colUserId",
                        "colEmployee",
                        "colTime",
                        "colPunch",
                        "colStatus",
                        "colSource",
                    ] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, app.attendance.records.len(), |mut row| {
                        let record = &app.attendance.records[row.index()];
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
                            ui.label(RichText::new(record_employee(record)).size(theme::FONT_SM));
                        });
                        row.col(|ui| {
                            ui.monospace(&record.timestamp);
                        });
                        row.col(|ui| {
                            ui.label(record.punch.to_string());
                        });
                        row.col(|ui| {
                            ui.label(record.status.to_string());
                        });
                        row.col(|ui| {
                            widgets::source_badge(ui, &record.source);
                        });
                    });
                });
        });
        ui.add_space(8.0);
        if widgets::pager(
            ui,
            &mut pager_page,
            app.attendance.page_size,
            app.attendance.total,
            s,
            records_loading,
        ) {
            page_changed = true;
        }
    });
    if page_changed {
        app.attendance.page = pager_page;
        app.refresh_attendance();
    }
}

fn start_export(app: &mut AppState, format: &str) {
    let (from, to, ip, search, from_tag, to_tag) = {
        let state = &app.attendance;
        (
            non_empty(&state.from),
            non_empty(&state.to),
            state.device.clone().filter(|ip| !ip.trim().is_empty()),
            non_empty(&state.search),
            if state.from.trim().is_empty() {
                "all".to_string()
            } else {
                state.from.trim().to_string()
            },
            if state.to.trim().is_empty() {
                "all".to_string()
            } else {
                state.to.trim().to_string()
            },
        )
    };
    let extension = format;
    let filename = format!("attendance-{from_tag}-{to_tag}.{extension}");
    let Some(path) = rfd::FileDialog::new()
        .set_file_name(&filename)
        .add_filter(format.to_uppercase(), &[extension])
        .save_file()
    else {
        return;
    };
    app.attendance.export_busy = true;
    app.send(Command::ExportAttendance {
        format: format.to_string(),
        path,
        from,
        to,
        ip,
        search,
    });
}

fn monthly_tab(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let mut apply = false;
    let loading = app.attendance.monthly_loading;
    widgets::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            widgets::form_label(ui, s.get("month"));
            if widgets::month_picker(ui, "att_month", &mut app.attendance.month) {
                apply = true;
            }
            if widgets::primary_button(ui, Some(Icon::Search), s.get("apply"), true).clicked() {
                apply = true;
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(s.get("monthlyHint"))
                .size(theme::FONT_XS)
                .color(theme::muted(ui)),
        );
    });
    if apply {
        app.refresh_monthly();
    }
    ui.add_space(12.0);
    if let Some(err) = &app.attendance.monthly_error {
        widgets::error_banner(ui, err);
        ui.add_space(8.0);
    }

    let selected = app.attendance.monthly_selected.clone();
    let mut clicked: Option<String> = None;
    widgets::titled_card_with_icon(ui, Some(Icon::Calendar), s.get("monthly"), |ui| {
        ui.label(
            RichText::new(s.tf(
                "paginationTotal",
                &[("total", &app.attendance.monthly.len().to_string())],
            ))
            .size(12.5)
            .color(theme::muted(ui)),
        );
        if loading {
            widgets::loading_row(ui, s.get("loading"));
        }
        if app.attendance.monthly.is_empty() {
            if !loading {
                widgets::empty_state(ui, s.get("noData"));
            }
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "monthly_summary_scroll", 880.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(240.0).at_least(160.0))
                .column(Column::initial(90.0).at_least(70.0))
                .column(Column::initial(104.0).at_least(80.0))
                .column(Column::initial(164.0).at_least(124.0))
                .column(Column::initial(164.0).at_least(124.0))
                .column(Column::remainder().at_least(100.0))
                .header(head_h, |mut header| {
                    for key in [
                        "colEmployee",
                        "colPunches",
                        "colDaysPresent",
                        "colFirstPunch",
                        "colLastPunch",
                        "colAction",
                    ] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, app.attendance.monthly.len(), |mut row| {
                        let item = &app.attendance.monthly[row.index()];
                        let is_selected =
                            selected.as_deref() == Some(item.user_id_on_device.as_str());
                        row.col(|ui| {
                            ui.add_space(8.0);
                            let label = employee_label(
                                &item.user_id_on_device,
                                item.user_name.as_deref(),
                                26,
                            );
                            if ui.selectable_label(is_selected, label).clicked() {
                                clicked = Some(item.user_id_on_device.clone());
                            }
                        });
                        row.col(|ui| {
                            ui.label(item.punch_count.to_string());
                        });
                        row.col(|ui| {
                            ui.label(item.days_present.to_string());
                        });
                        row.col(|ui| {
                            ui.monospace(format_timestamp(&item.first_punch));
                        });
                        row.col(|ui| {
                            ui.monospace(format_timestamp(&item.last_punch));
                        });
                        row.col(|ui| {
                            if widgets::small_button(ui, Some(Icon::Info), s.get("details"), true)
                                .clicked()
                            {
                                clicked = Some(item.user_id_on_device.clone());
                            }
                        });
                    });
                });
        });
    });
    if let Some(user_id) = clicked {
        if selected.as_deref() == Some(user_id.as_str()) {
            app.attendance.monthly_selected = None;
        } else {
            app.attendance.monthly_selected = Some(user_id);
        }
    }

    let selected = app.attendance.monthly_selected.clone();
    if let Some(user_id) = selected {
        if let Some(row) = app
            .attendance
            .monthly
            .iter()
            .find(|row| row.user_id_on_device == user_id)
        {
            let title = format!(
                "{} — {}",
                s.get("details"),
                employee_label(&row.user_id_on_device, row.user_name.as_deref(), 40)
            );
            ui.add_space(12.0);
            widgets::titled_card_with_icon(ui, Some(Icon::Info), &title, |ui| {
                monthly_days_table(ui, row, s);
            });
        }
    }
}

fn monthly_days_table(ui: &mut egui::Ui, row: &MonthlySummaryRow, s: crate::i18n::Bundle) {
    let row_h = widgets::row_height(ui);
    let head_h = widgets::header_height(ui);
    widgets::table_scroll(ui, "monthly_days_scroll", 600.0, |ui| {
        TableBuilder::new(ui)
            .vscroll(false)
            .striped(true)
            .resizable(true)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::initial(130.0).at_least(100.0))
            .column(Column::initial(160.0).at_least(120.0))
            .column(Column::initial(160.0).at_least(120.0))
            .column(Column::remainder().at_least(80.0))
            .header(head_h, |mut header| {
                for key in ["colDate", "colFirstPunch", "colLastPunch", "colPunches"] {
                    header.col(|ui| {
                        widgets::table_header(ui, s.get(key));
                    });
                }
            })
            .body(|body| {
                body.rows(row_h, row.days.len(), |mut table_row| {
                    let day: &MonthlyDayRow = &row.days[table_row.index()];
                    table_row.col(|ui| {
                        ui.add_space(8.0);
                        widgets::code_pill(ui, &day.date);
                    });
                    table_row.col(|ui| {
                        ui.monospace(format_timestamp(&day.first_punch));
                    });
                    table_row.col(|ui| {
                        ui.monospace(format_timestamp(&day.last_punch));
                    });
                    table_row.col(|ui| {
                        ui.label(day.punch_count.to_string());
                    });
                });
            });
    });
}

fn employee_label(user_id: &str, name: Option<&str>, max_chars: usize) -> String {
    let label = match name {
        Some(name) if !name.trim().is_empty() => format!("{user_id} — {name}"),
        _ => user_id.to_string(),
    };
    widgets::truncate(&label, max_chars)
}

fn daily_tab(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let options = device_options(&app.devices.list);
    let mut apply = false;
    let loading = app.attendance.daily_loading;

    widgets::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let state = &mut app.attendance;
        let selected_label = device_combo_label(&state.daily_device, &options, s.get("allDevices"));
        let mut device = state.daily_device.clone();
        ui.horizontal_wrapped(|ui| {
            widgets::form_label(ui, s.get("fromDate"));
            if widgets::date_picker(ui, "daily_from", &mut state.daily_from, "YYYY-MM-DD") {
                apply = true;
            }
            widgets::form_label(ui, s.get("toDate"));
            if widgets::date_picker(ui, "daily_to", &mut state.daily_to, "YYYY-MM-DD") {
                apply = true;
            }
            widgets::form_label(ui, s.get("device"));
            widgets::combo_box(ui, "daily_device_combo", 175.0, selected_label, |ui| {
                ui.selectable_value(&mut device, None, s.get("allDevices"));
                for (ip, label) in &options {
                    ui.selectable_value(&mut device, Some(ip.clone()), label);
                }
            });
            state.daily_device = device;
            widgets::form_label(ui, s.get("search"));
            let search_resp =
                widgets::text_input(ui, &mut state.daily_search, s.get("searchIdOnly"), 200.0);
            if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply = true;
            }
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            widgets::form_label(ui, s.get("scheduleType"));
            widgets::combo_box(
                ui,
                "daily_schedule_combo",
                140.0,
                schedule_label(&state.daily_schedule, s),
                |ui| {
                    for (value, key) in [
                        ("", "scheduleAll"),
                        ("OFFICE", "scheduleOffice"),
                        ("SHIFT", "scheduleShift"),
                    ] {
                        ui.selectable_value(
                            &mut state.daily_schedule,
                            value.to_string(),
                            s.get(key),
                        );
                    }
                },
            );
            widgets::form_label(ui, s.get("shiftCode"));
            shift_combo(ui, "daily_shift_combo", &mut state.daily_shift, s);
            widgets::form_label(ui, s.get("overrideShift"));
            shift_combo(ui, "daily_override_combo", &mut state.daily_override, s);
            if widgets::primary_button(ui, Some(Icon::Search), s.get("apply"), true).clicked() {
                apply = true;
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(s.get("dailyHint"))
                .size(theme::FONT_XS)
                .color(theme::muted(ui)),
        );
    });

    if apply {
        app.attendance.daily_page = 1;
        app.refresh_daily();
    }
    ui.add_space(12.0);
    if let Some(err) = &app.attendance.daily_error {
        widgets::error_banner(ui, err);
        ui.add_space(8.0);
    }

    let total = app.attendance.daily_total;
    let mut pager_page = app.attendance.daily_page;
    let mut page_changed = false;
    widgets::titled_card_with_icon(ui, Some(Icon::Clock), s.get("daily"), |ui| {
        ui.label(
            RichText::new(s.tf("paginationTotal", &[("total", &total.to_string())]))
                .size(12.5)
                .color(theme::muted(ui)),
        );
        if loading {
            widgets::loading_row(ui, s.get("loading"));
        }
        if app.attendance.daily_rows.is_empty() {
            if !loading {
                widgets::empty_state(ui, s.get("dailyEmpty"));
            }
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "daily_report_scroll", 1020.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(104.0).at_least(96.0))
                .column(Column::remainder().at_least(150.0))
                .column(Column::initial(88.0).at_least(78.0))
                .column(Column::initial(80.0).at_least(66.0))
                .column(Column::initial(80.0).at_least(66.0))
                .column(Column::initial(64.0).at_least(52.0))
                .column(Column::initial(60.0).at_least(50.0))
                .column(Column::initial(60.0).at_least(50.0))
                .column(Column::initial(60.0).at_least(50.0))
                .column(Column::initial(64.0).at_least(52.0))
                .column(Column::initial(140.0).at_least(120.0))
                .header(head_h, |mut header| {
                    for key in [
                        "colWorkDate",
                        "colEmployee",
                        "colShift",
                        "colCheckIn",
                        "colCheckOut",
                        "colWorkMinutes",
                        "colBreakMinutes",
                        "colLateMinutes",
                        "colEarlyMinutes",
                        "colPunches",
                        "colStatus",
                    ] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, app.attendance.daily_rows.len(), |mut row| {
                        let item = &app.attendance.daily_rows[row.index()];
                        row.col(|ui| {
                            ui.add_space(8.0);
                            widgets::code_pill(ui, &item.work_date);
                        });
                        row.col(|ui| {
                            ui.label(employee_label(
                                &item.user_id_on_device,
                                item.user_name.as_deref(),
                                26,
                            ));
                        });
                        row.col(|ui| {
                            widgets::badge(ui, widgets::shift_label(item.shift), theme::PRIMARY);
                        });
                        row.col(|ui| {
                            ui.monospace(&item.check_in);
                        });
                        row.col(|ui| {
                            ui.monospace(
                                item.check_out
                                    .as_deref()
                                    .map(widgets::dash_if_empty)
                                    .unwrap_or_else(|| "—".to_string()),
                            );
                        });
                        row.col(|ui| {
                            ui.label(item.work_minutes.to_string());
                        });
                        row.col(|ui| {
                            ui.label(item.break_minutes.to_string());
                        });
                        row.col(|ui| {
                            ui.label(item.late_minutes.to_string());
                        });
                        row.col(|ui| {
                            ui.label(item.early_leave_minutes.to_string());
                        });
                        row.col(|ui| {
                            ui.label(item.punch_count.to_string());
                        });
                        row.col(|ui| {
                            widgets::daily_status_badge(ui, item.status, s);
                        });
                    });
                });
        });
        ui.add_space(8.0);
        if widgets::pager(
            ui,
            &mut pager_page,
            app.attendance.daily_page_size,
            app.attendance.daily_total,
            s,
            loading,
        ) {
            page_changed = true;
        }
    });
    if page_changed {
        app.attendance.daily_page = pager_page;
        app.refresh_daily();
    }
}

fn schedule_label(value: &str, s: crate::i18n::Bundle) -> &'static str {
    match value {
        "OFFICE" => s.get("scheduleOffice"),
        "SHIFT" => s.get("scheduleShift"),
        _ => s.get("scheduleAll"),
    }
}

fn shift_combo(ui: &mut egui::Ui, id: &'static str, value: &mut String, s: crate::i18n::Bundle) {
    let selected = if value.is_empty() {
        s.get("shiftAll").to_string()
    } else {
        value.clone()
    };
    widgets::combo_box(ui, id, 120.0, selected, |ui| {
        ui.selectable_value(value, String::new(), s.get("shiftAll"));
        for code in ["OFFICE", "SHIFT_1", "SHIFT_2", "SHIFT_3"] {
            ui.selectable_value(value, code.to_string(), code);
        }
    });
}
