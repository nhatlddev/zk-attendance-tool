//! Devices page: network scan, probe, sync/backfill jobs and a slide-over
//! device-details drawer matching the web dashboard.

use eframe::egui::{self, CornerRadius, Margin, RichText, Sense, Stroke};
use egui_extras::{Column, TableBuilder};
use zk_api::application::jobs::JobSnapshot;
use zk_store::{DeviceStatus, StoredDevice};

use super::icons::{self, Icon};
use super::widgets;
use crate::backend::Command;
use crate::fonts;
use crate::state::{
    format_optional, format_timestamp, AppState, ConfirmAction, ConfirmState, DeviceDetailsUi,
};
use crate::theme;

enum DeviceAction {
    Probe(String, u16),
    Sync(String, u16),
    Backfill(StoredDevice),
    Details(StoredDevice),
}

/// Draw the devices page.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let is_admin = app.is_admin();
    let job_busy = app.job.is_some();
    let mut refresh = false;
    let mut sync_all = false;

    widgets::page_header_with_icon(
        ui,
        Icon::Desktop,
        s.get("navDevices"),
        s.get("devicesSub"),
        |ui| {
            if widgets::primary_button(
                ui,
                Some(Icon::Sync),
                s.get("syncAll"),
                !job_busy && is_admin,
            )
            .clicked()
            {
                sync_all = true;
            }
            if widgets::default_button(ui, Some(Icon::Refresh), s.get("refresh"), true).clicked() {
                refresh = true;
            }
        },
    );
    if !is_admin {
        ui.label(
            RichText::new(s.get("viewerReadOnly"))
                .size(theme::FONT_XS)
                .color(theme::muted(ui)),
        );
        ui.add_space(6.0);
    }
    if refresh {
        app.send(Command::RefreshDevices);
    }
    if sync_all {
        app.send(Command::StartSync {
            ip: None,
            port: None,
        });
    }

    // Scan + probe controls with equal width/height and wrapped hints.
    let mut start_scan: Option<String> = None;
    let mut start_probe: Option<(String, u16)> = None;
    let gap = 12.0_f32;
    let avail = ui.available_width();
    let mut render_scan = |ui: &mut egui::Ui| {
        widgets::titled_card_with_icon(ui, Some(Icon::Radar), s.get("scan"), |ui| {
            ui.set_min_height(104.0);
            ui.add(
                egui::Label::new(
                    RichText::new(s.get("scanHint"))
                        .size(theme::FONT_XS)
                        .color(theme::muted(ui)),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                widgets::form_label(ui, s.get("scanRange"));
                widgets::text_input(ui, &mut app.devices.range, "192.168.1.0/24", 190.0);
                if widgets::primary_button(
                    ui,
                    Some(Icon::Radar),
                    s.get("scan"),
                    is_admin && !job_busy,
                )
                .clicked()
                {
                    let range = app.devices.range.trim().to_string();
                    if !range.is_empty() {
                        start_scan = Some(range);
                    }
                }
            });
        });
    };
    let mut render_probe = |ui: &mut egui::Ui| {
        widgets::titled_card_with_icon(ui, Some(Icon::Plug), s.get("probe"), |ui| {
            ui.set_min_height(104.0);
            ui.add(
                egui::Label::new(
                    RichText::new(s.get("probeHint"))
                        .size(theme::FONT_XS)
                        .color(theme::muted(ui)),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                widgets::form_label(ui, s.get("ip"));
                widgets::text_input(ui, &mut app.devices.probe_ip, "192.168.1.201", 150.0);
                widgets::form_label(ui, s.get("port"));
                widgets::text_input(ui, &mut app.devices.probe_port, "4370", 72.0);
                if widgets::default_button(
                    ui,
                    Some(Icon::Plug),
                    s.get("probe"),
                    is_admin && !job_busy,
                )
                .clicked()
                {
                    let ip = app.devices.probe_ip.trim().to_string();
                    if !ip.is_empty() {
                        let port = app.devices.probe_port.trim().parse::<u16>().unwrap_or(4370);
                        start_probe = Some((ip, port));
                    }
                }
            });
        });
    };
    if avail >= 760.0 {
        let half_w = ((avail - gap) * 0.5).max(260.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                egui::vec2(half_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                render_scan,
            );
            ui.allocate_ui_with_layout(
                egui::vec2(half_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                render_probe,
            );
        });
    } else {
        render_scan(ui);
        ui.add_space(gap);
        render_probe(ui);
    }
    if let Some(range) = start_scan {
        app.send(Command::StartScan { range });
    }
    if let Some((ip, port)) = start_probe {
        app.send(Command::StartProbe { ip, port });
    }

    if let Some(job) = &app.job {
        ui.add_space(12.0);
        job_card(ui, job, s);
    }

    if let Some(err) = &app.devices.error {
        ui.add_space(12.0);
        widgets::error_banner(ui, err);
    }

    ui.add_space(12.0);
    let mut action: Option<DeviceAction> = None;
    widgets::titled_card_with_icon(ui, Some(Icon::Desktop), s.get("navDevices"), |ui| {
        if app.devices.loading && app.devices.list.is_empty() {
            widgets::loading_row(ui, s.get("loading"));
            return;
        }
        if app.devices.list.is_empty() {
            widgets::empty_state(ui, s.get("noData"));
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "devices_table_scroll", 1040.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(100.0).at_least(86.0))
                .column(Column::initial(145.0).at_least(100.0))
                .column(Column::initial(152.0).at_least(130.0))
                .column(Column::initial(76.0).at_least(60.0))
                .column(Column::initial(88.0).at_least(70.0))
                .column(Column::initial(152.0).at_least(120.0))
                .column(Column::remainder().at_least(280.0))
                .header(head_h, |mut header| {
                    for key in [
                        "colStatus",
                        "colName",
                        "ip",
                        "colUsersCount",
                        "colRecordsCount",
                        "colLastSync",
                        "colActions",
                    ] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, app.devices.list.len(), |mut row| {
                        let device = &app.devices.list[row.index()];
                        let ip = device.ip.clone();
                        let port = device.port;
                        row.col(|ui| {
                            ui.add_space(8.0);
                            widgets::device_status_badge(ui, device.status, s);
                        });
                        row.col(|ui| {
                            let name = device
                                .name
                                .as_deref()
                                .filter(|name| !name.trim().is_empty())
                                .unwrap_or("—");
                            ui.label(RichText::new(name).size(theme::FONT_SM));
                            if let Some(err) = &device.last_error {
                                icons::draw(ui, 14.0, Icon::Warning, theme::DANGER)
                                    .on_hover_text(err);
                            }
                        });
                        row.col(|ui| {
                            widgets::code_pill(ui, &format!("{ip}:{port}"));
                        });
                        row.col(|ui| {
                            ui.label(
                                device
                                    .users_count
                                    .map(|value| value.to_string())
                                    .unwrap_or_else(|| "—".to_string()),
                            );
                        });
                        row.col(|ui| {
                            ui.label(
                                device
                                    .records_count
                                    .map(|value| value.to_string())
                                    .unwrap_or_else(|| "—".to_string()),
                            );
                        });
                        row.col(|ui| {
                            ui.label(
                                RichText::new(format_optional(device.last_sync_at.as_deref()))
                                    .color(theme::muted(ui))
                                    .size(13.0),
                            );
                        });
                        row.col(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                if widgets::small_button(
                                    ui,
                                    Some(Icon::Plug),
                                    s.get("probe"),
                                    is_admin && !job_busy,
                                )
                                .clicked()
                                {
                                    action = Some(DeviceAction::Probe(ip.clone(), port));
                                }
                                if widgets::small_button(
                                    ui,
                                    Some(Icon::Sync),
                                    s.get("syncNow"),
                                    is_admin && !job_busy,
                                )
                                .clicked()
                                {
                                    action = Some(DeviceAction::Sync(ip.clone(), port));
                                }
                                if widgets::small_button(
                                    ui,
                                    Some(Icon::Download),
                                    s.get("backfill"),
                                    is_admin && !job_busy,
                                )
                                .clicked()
                                {
                                    action = Some(DeviceAction::Backfill(device.clone()));
                                }
                                if widgets::small_button(
                                    ui,
                                    Some(Icon::Info),
                                    s.get("details"),
                                    true,
                                )
                                .clicked()
                                {
                                    action = Some(DeviceAction::Details(device.clone()));
                                }
                            });
                        });
                    });
                });
        });
    });

    match action {
        Some(DeviceAction::Probe(ip, port)) => {
            app.send(Command::StartProbe { ip, port });
        }
        Some(DeviceAction::Sync(ip, port)) => {
            app.send(Command::StartSync {
                ip: Some(ip),
                port: Some(port),
            });
        }
        Some(DeviceAction::Backfill(device)) => {
            let ip = device.ip.clone();
            let port = device.port;
            let label = format!("{ip}:{port}");
            let records = device
                .records_count
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string());
            app.confirm = Some(ConfirmState {
                title: s.tf("backfillTitle", &[("device", &label)]),
                body: s.tf("backfillConfirm", &[("records", &records)]),
                ok_label: s.get("backfill").to_string(),
                action: ConfirmAction::Backfill { ip, port },
            });
        }
        Some(DeviceAction::Details(device)) => {
            app.devices.details = Some(DeviceDetailsUi::new(device));
            app.load_status_history();
        }
        None => {}
    }

    let ctx = ui.ctx().clone();
    details_drawer(app, &ctx);
}

/// Progress panel styled after `.job-progress` in `web/src/styles.css`.
fn job_card(ui: &mut egui::Ui, job: &JobSnapshot, s: crate::i18n::Bundle) {
    let failed = job.state == "failed";
    let accent = if failed {
        theme::DANGER
    } else {
        theme::PRIMARY
    };
    egui::Frame::new()
        .fill(accent.gamma_multiply(0.06))
        .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.32)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if !failed {
                    ui.spinner();
                } else {
                    icons::draw(ui, 16.0, Icon::Warning, theme::DANGER);
                }
                let kind = s.get(job_kind_key(&job.kind));
                let target = job
                    .device
                    .as_ref()
                    .map(|device| format!(" — {}:{}", device.ip, device.port))
                    .unwrap_or_default();
                ui.label(RichText::new(format!("{kind}{target}")).font(fonts::semibold(14.5)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let elapsed = format!("{:.1}s", job.elapsed_ms as f64 / 1000.0);
                    widgets::badge(ui, &s.tf("jobElapsed", &[("time", &elapsed)]), accent);
                });
            });
            ui.add_space(6.0);
            let phase = s.get(phase_key(&job.phase));
            let percent = job.percent.map(|value| format!("{value:.0}%"));
            let label = match percent {
                Some(percent) => format!("{phase} · {percent}"),
                None => phase.to_string(),
            };
            let progress = egui::ProgressBar::new(
                (job.percent.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0) as f32,
            )
            .desired_height(8.0)
            .corner_radius(CornerRadius::same(4))
            .fill(accent)
            .animate(job.percent.is_none() && !failed);
            ui.add(progress);
            let mut meta: Vec<String> = Vec::new();
            if let Some(stored) = job.stored {
                let stored_text = stored.to_string();
                meta.push(s.tf("jobStored", &[("n", &stored_text)]));
            }
            if let (Some(processed), Some(total)) = (job.processed, job.total) {
                meta.push(format!("{processed}/{total}"));
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(label)
                        .size(theme::FONT_XS)
                        .color(theme::label_color(ui)),
                );
                if !meta.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(meta.join(" · "))
                                .size(theme::FONT_XS)
                                .color(theme::muted(ui)),
                        );
                    });
                }
            });
            if let Some(message) = &job.message {
                if !message.trim().is_empty() {
                    ui.label(
                        RichText::new(message)
                            .size(theme::FONT_XS)
                            .color(theme::muted(ui)),
                    );
                }
            }
        });
}

fn job_kind_key(kind: &str) -> &'static str {
    match kind {
        "probe" => "jobKindProbe",
        "scan" => "jobKindScan",
        "sync" => "jobKindSync",
        "backfill" => "jobKindBackfill",
        "attendance" => "jobKindAttendance",
        _ => "jobPhaseWorking",
    }
}

fn phase_key(phase: &str) -> &'static str {
    match phase {
        "queued" => "jobPhaseQueued",
        "connecting" => "jobPhaseConnecting",
        "reading_info" => "jobPhaseReadingInfo",
        "reading_users" => "jobPhaseReadingUsers",
        "downloading" => "jobPhaseDownloading",
        "persisting" => "jobPhasePersisting",
        "scanning" => "jobPhaseScanning",
        "syncing" => "jobPhaseSyncing",
        "done" => "jobPhaseDone",
        "failed" => "jobPhaseFailed",
        _ => "jobPhaseWorking",
    }
}

/// Slide-over right drawer with dimmed backdrop matching `DeviceDetailsDrawer.tsx`.
fn details_drawer(app: &mut AppState, ctx: &egui::Context) {
    let Some(details) = &app.devices.details else {
        return;
    };
    let s = app.bundle;
    let device = details.device.clone();
    let history = details.history.clone();
    let total = details.total;
    let page = details.page;
    let page_size = details.page_size;
    let loading = details.loading;
    let error = details.error.clone();

    let dark = ctx.style().visuals.dark_mode;
    let screen = ctx.screen_rect();
    let drawer_w = 560.0_f32.min((screen.width() - 48.0).max(320.0));
    let mut open = true;
    let mut new_page: Option<u32> = None;

    // Backdrop click-blocker.
    egui::Area::new(egui::Id::new("device_drawer_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, theme::backdrop_color());
            if resp.clicked() {
                open = false;
            }
        });

    egui::Area::new(egui::Id::new("device_drawer_panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(screen.right() - drawer_w, screen.top()))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::card_bg_dark(dark))
                .stroke(Stroke::new(1.0_f32, theme::border_dark(dark)))
                .shadow(theme::popup_shadow(dark))
                .inner_margin(Margin::same(22))
                .show(ui, |ui| {
                    ui.set_width(drawer_w - 44.0);
                    ui.set_height(screen.height() - 44.0);

                    // Drawer header.
                    ui.horizontal(|ui| {
                        icons::draw(ui, 18.0, Icon::Desktop, theme::PRIMARY);
                        ui.label(
                            RichText::new(format!("{} — {}", s.get("deviceDetails"), device.ip))
                                .font(fonts::semibold(17.0)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::icon_button(ui, Icon::Close, s.get("cancel")).clicked() {
                                open = false;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(10.0);

                    egui::ScrollArea::vertical()
                        .id_salt("device_drawer_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Frame::new()
                                .fill(theme::table_head_bg(ui))
                                .stroke(Stroke::new(1.0_f32, theme::border(ui)))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(14))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    egui::Grid::new("device_details_grid")
                                        .num_columns(4)
                                        .spacing([18.0, 10.0])
                                        .show(ui, |ui| {
                                            widgets::field(ui, s.get("ip"), &device.ip);
                                            widgets::field(
                                                ui,
                                                s.get("port"),
                                                &device.port.to_string(),
                                            );
                                            ui.end_row();
                                            widgets::field(
                                                ui,
                                                s.get("colName"),
                                                &widgets::optional(device.name.as_deref()),
                                            );
                                            widgets::field(
                                                ui,
                                                s.get("colModel"),
                                                &widgets::optional(device.model.as_deref()),
                                            );
                                            ui.end_row();
                                            widgets::field(
                                                ui,
                                                s.get("colSerial"),
                                                &widgets::optional(device.serial.as_deref()),
                                            );
                                            widgets::field(
                                                ui,
                                                s.get("colUsersCount"),
                                                &device
                                                    .users_count
                                                    .map(|value| value.to_string())
                                                    .unwrap_or_else(|| "—".to_string()),
                                            );
                                            ui.end_row();
                                            widgets::field(
                                                ui,
                                                s.get("colRecordsCount"),
                                                &device
                                                    .records_count
                                                    .map(|value| value.to_string())
                                                    .unwrap_or_else(|| "—".to_string()),
                                            );
                                            widgets::field(
                                                ui,
                                                s.get("colLastSync"),
                                                &format_optional(device.last_sync_at.as_deref()),
                                            );
                                            ui.end_row();
                                            widgets::field(
                                                ui,
                                                s.get("colFirstSeen"),
                                                &format_timestamp(&device.first_seen),
                                            );
                                            widgets::field(
                                                ui,
                                                s.get("colLastSeen"),
                                                &format_timestamp(&device.last_seen),
                                            );
                                            ui.end_row();
                                            ui.label(
                                                RichText::new(s.get("colStatus"))
                                                    .size(12.0)
                                                    .color(theme::muted(ui)),
                                            );
                                            widgets::device_status_badge(ui, device.status, s);
                                            widgets::field(
                                                ui,
                                                s.get("colUpdated"),
                                                &format_timestamp(&device.modified_at),
                                            );
                                            ui.label("");
                                            ui.end_row();
                                        });
                                });

                            if let Some(err) = &device.last_error {
                                ui.add_space(10.0);
                                widgets::error_banner(ui, err);
                            }

                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                icons::draw(ui, 15.0, Icon::Clock, theme::PRIMARY);
                                ui.label(
                                    RichText::new(s.get("history")).font(fonts::semibold(15.0)),
                                );
                                if loading {
                                    ui.spinner();
                                }
                            });
                            ui.add_space(6.0);
                            if let Some(err) = &error {
                                widgets::error_banner(ui, err);
                            }
                            if !history.is_empty() {
                                let row_h = widgets::row_height(ui);
                                let head_h = widgets::header_height(ui);
                                widgets::table_scroll(ui, "device_history_scroll", 460.0, |ui| {
                                    TableBuilder::new(ui)
                                        .vscroll(false)
                                        .striped(true)
                                        .resizable(true)
                                        .cell_layout(egui::Layout::left_to_right(
                                            egui::Align::Center,
                                        ))
                                        .column(Column::initial(155.0).at_least(125.0))
                                        .column(Column::initial(94.0).at_least(80.0))
                                        .column(Column::remainder().at_least(140.0))
                                        .header(head_h, |mut header| {
                                            for key in ["colTime", "colStatus", "colDetail"] {
                                                header.col(|ui| {
                                                    widgets::table_header(ui, s.get(key));
                                                });
                                            }
                                        })
                                        .body(|body| {
                                            body.rows(row_h, history.len(), |mut row| {
                                                let event = &history[row.index()];
                                                row.col(|ui| {
                                                    ui.add_space(8.0);
                                                    ui.monospace(format_timestamp(&event.ts));
                                                });
                                                row.col(|ui| {
                                                    widgets::device_status_badge(
                                                        ui,
                                                        DeviceStatus::parse(event.status.as_str()),
                                                        s,
                                                    );
                                                });
                                                row.col(|ui| {
                                                    ui.label(&event.detail)
                                                        .on_hover_text(&event.detail);
                                                });
                                            });
                                        });
                                });
                                ui.add_space(8.0);
                                let mut current = page;
                                if widgets::pager(ui, &mut current, page_size, total, s, loading) {
                                    new_page = Some(current);
                                }
                            } else if !loading {
                                widgets::empty_state(ui, s.get("noData"));
                            }
                        });
                });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    if !open {
        app.devices.details = None;
    }
    if let Some(page) = new_page {
        if let Some(details) = &mut app.devices.details {
            details.page = page;
        }
        app.load_status_history();
    }
}
