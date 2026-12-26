//! Live trace page: background auto-live switch and realtime punch feed.

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

use super::icons::Icon;
use super::widgets;
use crate::backend::{Command, LiveItem};
use crate::state::AppState;
use crate::theme;

/// Draw the live page.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let is_admin = app.is_admin();
    let mut refresh = false;
    widgets::page_header_with_icon(ui, Icon::Bolt, s.get("navLive"), s.get("liveSub"), |ui| {
        if widgets::default_button(ui, Some(Icon::Refresh), s.get("refresh"), true).clicked() {
            refresh = true;
        }
    });
    if refresh {
        app.send(Command::RefreshAutoLive);
        app.send(Command::RefreshDevices);
    }

    // Auto-live card with Ant Design pill switch.
    let mut toggle: Option<bool> = None;
    widgets::titled_card_with_icon(ui, Some(Icon::Sync), s.get("autoLiveTitle"), |ui| {
        ui.label(
            RichText::new(s.get("autoLiveHint"))
                .size(theme::FONT_XS)
                .color(theme::muted(ui)),
        );
        ui.add_space(10.0);
        match &app.auto_live {
            Some(status) => {
                let enabled = status.enabled;
                let locked = status.locked;
                let can_edit = is_admin && !locked && !app.auto_live_busy;
                ui.horizontal(|ui| {
                    if widgets::toggle_switch(ui, enabled, can_edit).clicked() && can_edit {
                        toggle = Some(!enabled);
                    }
                    let (key, color) = if enabled {
                        ("autoLiveOn", theme::SUCCESS)
                    } else {
                        ("autoLiveOff", theme::muted(ui))
                    };
                    widgets::status_badge(ui, s.get(key), color);
                    widgets::badge(
                        ui,
                        &format!("{}: {}", s.get("autoLiveActive"), status.active_captures),
                        theme::PRIMARY,
                    );
                    if app.auto_live_busy {
                        ui.spinner();
                    }
                    if locked {
                        ui.label(
                            RichText::new(s.get("autoLiveLockedEnv"))
                                .size(12.0)
                                .color(theme::muted(ui)),
                        );
                    } else if !is_admin {
                        ui.label(
                            RichText::new(s.get("autoLiveAdminOnly"))
                                .size(12.0)
                                .color(theme::muted(ui)),
                        );
                    }
                });
            }
            None => {
                widgets::loading_row(ui, s.get("loading"));
            }
        }
    });
    if let Some(enabled) = toggle {
        app.auto_live_busy = true;
        app.send(Command::SetAutoLive { enabled });
    }

    ui.add_space(12.0);

    // Trace controls.
    let mut selected = app.live.selected_device.clone();
    let device_options: Vec<(String, String)> = app
        .devices
        .list
        .iter()
        .map(|device| {
            let key = format!("{}:{}", device.ip, device.port);
            let label = device
                .name
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .map(|name| format!("{name} ({key})"))
                .unwrap_or_else(|| key.clone());
            (key, label)
        })
        .collect();
    let selected_label = selected
        .as_ref()
        .and_then(|key| {
            device_options
                .iter()
                .find(|(option, _)| option == key)
                .map(|(_, label)| label.clone())
        })
        .unwrap_or_else(|| s.get("liveManual").to_string());

    let active = app.live.active_target.clone();
    let status = app.live.status.clone();
    let mut start_trace = false;
    let mut stop_trace = false;
    widgets::titled_card_with_icon(ui, Some(Icon::Bolt), s.get("trace"), |ui| {
        ui.label(
            RichText::new(s.get("liveHint"))
                .size(theme::FONT_XS)
                .color(theme::muted(ui)),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            widgets::form_label(ui, s.get("liveDevice"));
            widgets::combo_box(ui, "live_device_combo", 240.0, selected_label, |ui| {
                ui.selectable_value(&mut selected, None, s.get("liveManual"));
                for (key, label) in &device_options {
                    ui.selectable_value(&mut selected, Some(key.clone()), label);
                }
            });
            ui.separator();
            widgets::form_label(ui, s.get("ip"));
            widgets::text_input(ui, &mut app.live.ip, "192.168.1.201", 160.0);
            widgets::form_label(ui, s.get("port"));
            widgets::text_input(ui, &mut app.live.port, "4370", 76.0);
        });

        if selected != app.live.selected_device {
            app.live.selected_device = selected.clone();
            if let Some(device) = selected.as_ref().and_then(|key| {
                app.devices
                    .list
                    .iter()
                    .find(|device| format!("{}:{}", device.ip, device.port) == *key)
            }) {
                app.live.ip = device.ip.clone();
                app.live.port = device.port.to_string();
            }
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let status_color = match status.as_str() {
                "active" => theme::SUCCESS,
                "connecting" | "reconnecting" => theme::WARNING,
                "stopped" => theme::DANGER,
                _ => theme::muted(ui),
            };
            widgets::status_badge(ui, &live_status_label(&status, s), status_color);
            if active.is_some() {
                if widgets::danger_button(ui, Some(Icon::Stop), s.get("liveStop"), true).clicked() {
                    stop_trace = true;
                }
            } else {
                let valid_target =
                    !app.live.ip.trim().is_empty() && app.live.port.trim().parse::<u16>().is_ok();
                if widgets::primary_button(ui, Some(Icon::Play), s.get("liveStart"), valid_target)
                    .clicked()
                {
                    start_trace = true;
                }
            }
        });
        if let Some(err) = &app.live.error {
            ui.add_space(8.0);
            widgets::error_banner(ui, err);
        }
    });

    if stop_trace {
        app.send(Command::StopLive);
    }
    if start_trace {
        let ip = app.live.ip.trim().to_string();
        if let Ok(port) = app.live.port.trim().parse::<u16>() {
            app.live.error = None;
            app.live.status = "connecting".to_string();
            app.send(Command::SubscribeLive { ip, port });
        }
    }

    ui.add_space(12.0);
    widgets::titled_card_with_icon(ui, Some(Icon::Clock), s.get("liveFeed"), |ui| {
        if app.live.items.is_empty() {
            widgets::empty_state(ui, s.get("liveHint"));
            return;
        }
        // Clean dark console surface matching `.codeblock pre` in web styles.css.
        egui::Frame::new()
            .fill(Color32::from_rgb(15, 23, 34))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(36, 48, 66)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("live_feed_scroll")
                    .max_height(420.0)
                    .auto_shrink([false, true])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for item in &app.live.items {
                            let (dot_color, text) = format_live_item(item);
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 14.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(r.center(), 3.2, dot_color);
                                ui.label(RichText::new(text).monospace().size(13.0).color(
                                    if item.kind == "error" {
                                        Color32::from_rgb(255, 140, 138)
                                    } else {
                                        Color32::from_rgb(215, 227, 244)
                                    },
                                ));
                            });
                        }
                    });
            });
    });
}

fn live_status_label(status: &str, s: crate::i18n::Bundle) -> String {
    match status {
        "idle" => s.get("liveIdle").to_string(),
        "active" => s.get("liveActive").to_string(),
        "connecting" => s.get("liveConnecting").to_string(),
        "reconnecting" => s.get("liveReconnecting").to_string(),
        "stopped" => s.get("liveStopped").to_string(),
        other => other.to_string(),
    }
}

fn format_live_item(item: &LiveItem) -> (Color32, String) {
    match item.kind.as_str() {
        "punch" => (theme::SUCCESS, item.text.clone()),
        "state" => {
            let state = item.state.as_deref().unwrap_or("");
            let color = match state {
                "active" => theme::SUCCESS,
                "reconnecting" => theme::WARNING,
                _ => Color32::from_rgb(148, 163, 184),
            };
            let text = if item.text.trim().is_empty() {
                state.to_string()
            } else {
                format!("{state} — {}", item.text)
            };
            (color, text)
        }
        "error" => (theme::DANGER, item.text.clone()),
        _ => (Color32::from_rgb(148, 163, 184), item.text.clone()),
    }
}
