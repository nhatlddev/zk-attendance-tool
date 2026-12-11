//! Settings tab: language, UI, network, data and information.

use eframe::egui;

use crate::i18n;
use crate::state::{AppState, VERSION};
use zk_core::{Language, ThemeMode};

/// Draw the settings tab.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.t();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(s.settings_title).strong().size(20.0));
            ui.separator();

            // --- UI ---
            ui.label(egui::RichText::new(s.sec_ui).strong().size(17.0));
            egui::Grid::new("cai_dat_giao_dien")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    ui.label(s.label_language);
                    let mut language = app.settings.language;
                    egui::ComboBox::from_id_salt("cd_ngon_ngu")
                        .selected_text(i18n::language_name(language))
                        .show_ui(ui, |ui| {
                            for candidate in Language::ALL {
                                if ui
                                    .selectable_label(
                                        language == candidate,
                                        i18n::language_name(candidate),
                                    )
                                    .clicked()
                                {
                                    language = candidate;
                                }
                            }
                        });
                    if language != app.settings.language {
                        app.set_language(language);
                    }
                    ui.end_row();

                    ui.label(s.label_theme);
                    let mut theme = app.settings.theme;
                    let theme_text = match theme {
                        ThemeMode::Dark => s.theme_dark,
                        ThemeMode::Light => s.theme_light,
                        ThemeMode::System => s.theme_system,
                    };
                    egui::ComboBox::from_id_salt("cd_theme")
                        .selected_text(theme_text)
                        .show_ui(ui, |ui| {
                            for (mode, label) in [
                                (ThemeMode::Dark, s.theme_dark),
                                (ThemeMode::Light, s.theme_light),
                                (ThemeMode::System, s.theme_system),
                            ] {
                                if ui.selectable_label(theme == mode, label).clicked() {
                                    theme = mode;
                                }
                            }
                        });
                    if theme != app.settings.theme {
                        app.settings.theme = theme;
                        app.apply_theme(ui.ctx());
                        app.dirty = true;
                    }
                    ui.end_row();

                    ui.label(s.label_ui_scale);
                    let mut scale = app.settings.ui_scale;
                    if ui
                        .add(
                            egui::Slider::new(&mut scale, 0.8..=1.6)
                                .fixed_decimals(2)
                                .text(s.ui_scale_hint),
                        )
                        .changed()
                    {
                        app.settings.ui_scale = scale;
                        app.apply_theme(ui.ctx());
                        app.dirty = true;
                    }
                    ui.end_row();
                });

            ui.separator();

            // --- Network & devices ---
            ui.label(egui::RichText::new(s.sec_network).strong().size(17.0));
            egui::Grid::new("cai_dat_mang")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    ui.label(s.label_port);
                    ui.add(
                        egui::DragValue::new(&mut app.settings.port)
                            .range(1.0..=65535.0)
                            .speed(1.0),
                    );
                    ui.end_row();

                    ui.label(s.label_password);
                    ui.add(egui::DragValue::new(&mut app.settings.password).speed(1.0));
                    ui.end_row();

                    ui.label(s.label_timeout);
                    ui.add(
                        egui::DragValue::new(&mut app.settings.timeout_ms)
                            .range(200.0..=600_000.0)
                            .speed(100.0),
                    );
                    ui.end_row();

                    ui.label(s.label_threads);
                    ui.add(
                        egui::DragValue::new(&mut app.settings.scan_threads)
                            .range(1.0..=256.0)
                            .speed(1.0),
                    );
                    ui.end_row();

                    ui.label(s.chk_verify);
                    ui.checkbox(&mut app.settings.verify_zk, s.chk_verify_hint);
                    ui.end_row();

                    ui.label(s.chk_try_udp);
                    ui.checkbox(&mut app.settings.try_udp, s.chk_try_udp_hint);
                    ui.end_row();

                    ui.label(s.chk_preload);
                    ui.checkbox(&mut app.settings.preload_history, s.chk_preload_hint);
                    ui.end_row();

                    ui.label(s.chk_reconnect);
                    ui.checkbox(&mut app.settings.auto_reconnect, "");
                    ui.end_row();
                });

            ui.separator();

            // --- Data ---
            ui.label(egui::RichText::new(s.sec_storage).strong().size(17.0));
            ui.label(i18n::fmt(
                s.data_dir,
                &app.data_dir.display().to_string(),
            ));
            ui.horizontal_wrapped(|ui| {
                if ui.button(s.btn_open_dir).clicked() {
                    app.open_data_dir();
                }
                if app.confirm_reset {
                    ui.label(
                        egui::RichText::new(s.reset_cache_confirm)
                            .color(egui::Color32::from_rgb(235, 185, 80)),
                    );
                    if ui.button(s.btn_confirm).clicked() {
                        app.reset_cache();
                        app.confirm_reset = false;
                    }
                    if ui.button(s.btn_cancel).clicked() {
                        app.confirm_reset = false;
                    }
                } else if ui.button(s.btn_reset_cache).clicked() {
                    app.confirm_reset = true;
                }
                if ui.button(s.btn_save_settings).clicked() {
                    app.save_now();
                }
            });
            ui.label(egui::RichText::new(s.limits_note).small().weak());

            ui.separator();

            // --- Information ---
            ui.label(egui::RichText::new(s.sec_about).strong().size(17.0));
            ui.label(i18n::fmt(s.version, VERSION));
            ui.label(egui::RichText::new(s.about_note).weak());
            ui.add_space(8.0);
        });
}
