//! Top toolbar: IP range, quick configuration and action buttons.

use eframe::egui;

use crate::i18n;
use crate::state::AppState;
use zk_core::{Language, ThemeMode};

/// Draw the toolbar.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.t();
    ui.add_space(4.0);

    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(s.app_name).strong().size(18.0));
        ui.separator();
        ui.label(s.label_range);
        ui.add(
            egui::TextEdit::singleline(&mut app.settings.range)
                .hint_text(s.range_hint)
                .desired_width(190.0),
        );
        if ui.button(s.btn_local_range).clicked() {
            if let Some(cidr) = zk_core::net::local_network_cidr() {
                app.settings.range = cidr;
            }
        }
        ui.separator();
        ui.label(s.label_port);
        ui.add(
            egui::DragValue::new(&mut app.settings.port)
                .range(1.0..=65535.0)
                .speed(1.0),
        );
        ui.label(s.label_password);
        ui.add(egui::DragValue::new(&mut app.settings.password).speed(1.0));
        ui.label(s.label_timeout);
        ui.add(
            egui::DragValue::new(&mut app.settings.timeout_ms)
                .range(200.0..=600_000.0)
                .speed(100.0),
        );
        ui.label(s.label_threads);
        ui.add(
            egui::DragValue::new(&mut app.settings.scan_threads)
                .range(1.0..=256.0)
                .speed(1.0),
        );
    });

    ui.horizontal_wrapped(|ui| {
        let s = app.t();
        // Pick the language right on the toolbar.
        let mut new_language = None;
        egui::ComboBox::from_id_salt("chon_ngon_ngu")
            .selected_text(app.language_name(app.settings.language))
            .show_ui(ui, |ui| {
                for language in Language::ALL {
                    let name = i18n::language_name(language);
                    if ui
                        .selectable_label(app.settings.language == language, name)
                        .clicked()
                    {
                        new_language = Some(language);
                    }
                }
            });
        if let Some(language) = new_language {
            app.set_language(language);
        }

        // Pick the light/dark/system theme.
        let theme_text = match app.settings.theme {
            ThemeMode::Dark => s.theme_dark,
            ThemeMode::Light => s.theme_light,
            ThemeMode::System => s.theme_system,
        };
        let mut new_theme = None;
        egui::ComboBox::from_id_salt("chon_theme")
            .selected_text(theme_text)
            .show_ui(ui, |ui| {
                for (mode, label) in [
                    (ThemeMode::Dark, s.theme_dark),
                    (ThemeMode::Light, s.theme_light),
                    (ThemeMode::System, s.theme_system),
                ] {
                    if ui
                        .selectable_label(app.settings.theme == mode, label)
                        .clicked()
                    {
                        new_theme = Some(mode);
                    }
                }
            });
        if let Some(mode) = new_theme {
            app.settings.theme = mode;
            app.apply_theme(ui.ctx());
            app.dirty = true;
        }

        ui.label(s.label_ui_scale);
        let mut scale = app.settings.ui_scale;
        if ui
            .add(
                egui::DragValue::new(&mut scale)
                    .range(0.8..=1.6)
                    .speed(0.02)
                    .fixed_decimals(2),
            )
            .on_hover_text(s.ui_scale_hint)
            .changed()
        {
            app.settings.ui_scale = scale;
            ui.ctx().set_zoom_factor(scale);
            app.dirty = true;
        }
    });

    ui.horizontal_wrapped(|ui| {
        let s = app.t();
        if app.scanning {
            if ui
                .button(egui::RichText::new(s.btn_stop_scan).strong())
                .clicked()
            {
                app.stop_scan();
            }
        } else if ui
            .button(egui::RichText::new(s.btn_scan).strong())
            .clicked()
        {
            app.start_scan();
        }
        ui.separator();

        let has_devices = !app.devices.is_empty();
        if ui
            .add_enabled(has_devices, egui::Button::new(s.btn_probe_all))
            .clicked()
        {
            app.probe_all();
        }
        if ui
            .add_enabled(has_devices, egui::Button::new(s.btn_fetch_all))
            .clicked()
        {
            app.fetch_all();
        }
        if ui
            .add_enabled(has_devices, egui::Button::new(s.btn_trace_all))
            .clicked()
        {
            app.trace_all();
        }
        if ui
            .add_enabled(has_devices, egui::Button::new(s.btn_stop_all_trace))
            .clicked()
        {
            app.stop_all_trace();
        }
        ui.separator();
        if ui.button(s.btn_save).clicked() {
            app.save_now();
        }
        if ui.button(s.btn_clear_records).clicked() {
            app.clear_records();
        }
        ui.separator();

        let mut verify = app.settings.verify_zk;
        if ui
            .checkbox(&mut verify, s.chk_verify)
            .on_hover_text(s.chk_verify_hint)
            .changed()
        {
            app.settings.verify_zk = verify;
            app.dirty = true;
        }
        let mut try_udp = app.settings.try_udp;
        if ui
            .checkbox(&mut try_udp, s.chk_try_udp)
            .on_hover_text(s.chk_try_udp_hint)
            .changed()
        {
            app.settings.try_udp = try_udp;
            app.dirty = true;
        }
        let mut preload = app.settings.preload_history;
        if ui
            .checkbox(&mut preload, s.chk_preload)
            .on_hover_text(s.chk_preload_hint)
            .changed()
        {
            app.settings.preload_history = preload;
            app.dirty = true;
        }
        let mut reconnect = app.settings.auto_reconnect;
        if ui.checkbox(&mut reconnect, s.chk_reconnect).changed() {
            app.settings.auto_reconnect = reconnect;
            app.dirty = true;
        }

        if app.scan_total > 0 {
            let fraction =
                (app.scan_checked as f32 / app.scan_total.max(1) as f32).clamp(0.0, 1.0);
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(150.0)
                    .text(format!("{}/{}", app.scan_checked, app.scan_total)),
            );
        }
    });
    ui.add_space(4.0);
}
