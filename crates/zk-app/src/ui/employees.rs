//! Employees directory synced from the terminals.

use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};

use super::icons::Icon;
use super::widgets;
use crate::state::{format_timestamp, AppState};
use crate::theme;

/// Draw the employees page.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let mut apply = false;
    let mut refresh = false;
    widgets::page_header_with_icon(
        ui,
        Icon::Users,
        s.get("navEmployees"),
        s.get("employeesSub"),
        |ui| {
            if widgets::default_button(ui, Some(Icon::Refresh), s.get("refresh"), true).clicked() {
                refresh = true;
            }
        },
    );
    if refresh {
        app.employees.page = 1;
        app.employees.loading = true;
        app.refresh_employees();
    }

    widgets::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            widgets::form_label(ui, s.get("search"));
            let response =
                widgets::text_input(ui, &mut app.employees.search, s.get("searchNameId"), 280.0);
            if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                apply = true;
            }
            if widgets::primary_button(ui, Some(Icon::Search), s.get("apply"), true).clicked() {
                apply = true;
            }
        });
    });
    if apply {
        app.employees.page = 1;
        app.employees.loading = true;
        app.refresh_employees();
    }
    ui.add_space(12.0);

    if let Some(err) = &app.employees.error {
        widgets::error_banner(ui, err);
        ui.add_space(8.0);
    }

    let loading = app.employees.loading;
    let total = app.employees.total;
    let mut pager_page = app.employees.page;
    let mut page_changed = false;
    widgets::titled_card_with_icon(ui, Some(Icon::Users), s.get("employeesTotal"), |ui| {
        ui.label(
            RichText::new(s.tf("paginationTotal", &[("total", &total.to_string())]))
                .size(12.5)
                .color(theme::muted(ui)),
        );
        if loading {
            widgets::loading_row(ui, s.get("loading"));
        }
        if app.employees.rows.is_empty() {
            if !loading {
                widgets::empty_state(ui, s.get("noData"));
            }
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "employees_table_scroll", 780.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(220.0).at_least(130.0))
                .column(Column::initial(130.0).at_least(90.0))
                .column(Column::initial(160.0).at_least(120.0))
                .column(Column::initial(90.0).at_least(70.0))
                .column(Column::remainder().at_least(150.0))
                .header(head_h, |mut header| {
                    for key in [
                        "colEmployee",
                        "colUserId",
                        "colDevice",
                        "colPrivilege",
                        "colUpdated",
                    ] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, app.employees.rows.len(), |mut row| {
                        let employee = &app.employees.rows[row.index()];
                        row.col(|ui| {
                            ui.add_space(8.0);
                            let name = employee.name.trim();
                            ui.label(
                                RichText::new(if name.is_empty() { "—" } else { name })
                                    .size(theme::FONT_SM),
                            );
                        });
                        row.col(|ui| {
                            widgets::code_pill(ui, &employee.user_id_on_device);
                        });
                        row.col(|ui| {
                            widgets::code_pill(
                                ui,
                                &format!("{}:{}", employee.device_ip, employee.device_port),
                            );
                        });
                        row.col(|ui| {
                            ui.label(employee.privilege.to_string());
                        });
                        row.col(|ui| {
                            ui.label(
                                RichText::new(format_timestamp(&employee.modified_at))
                                    .color(theme::muted(ui))
                                    .size(theme::FONT_SM),
                            );
                        });
                    });
                });
        });
        ui.add_space(8.0);
        if widgets::pager(
            ui,
            &mut pager_page,
            app.employees.page_size,
            app.employees.total,
            s,
            loading,
        ) {
            page_changed = true;
        }
    });
    if page_changed {
        app.employees.page = pager_page;
        app.employees.loading = true;
        app.refresh_employees();
    }
}
