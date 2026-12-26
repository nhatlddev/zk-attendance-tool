//! Login screen matching `web/src/features/auth/LoginPage.tsx` with
//! floating top-right language/theme controls and centered brand mark.

use eframe::egui::{self, RichText};
use zk_core::{Language, ThemeMode};

use super::icons::{self, Icon};
use super::widgets;
use crate::backend::Command;
use crate::fonts;
use crate::i18n;
use crate::state::{AppState, Screen};
use crate::theme;

/// Draw the login screen.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;

    // Floating top-right language + theme controls (`.login-controls`).
    let mut lang = app.prefs.language;
    let mut next_theme: Option<ThemeMode> = None;
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(18.0);
            let is_dark = ui.visuals().dark_mode;
            let theme_icon = if is_dark { Icon::Moon } else { Icon::Sun };
            let theme_label = if is_dark {
                s.get("dark")
            } else {
                s.get("light")
            };
            if widgets::default_button(ui, Some(theme_icon), theme_label, true).clicked() {
                next_theme = Some(if is_dark {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                });
            }
            ui.add_space(6.0);
            widgets::combo_box(
                ui,
                "login_language",
                126.0,
                i18n::language_name(lang),
                |ui| {
                    for option in Language::ALL {
                        ui.selectable_value(&mut lang, option, i18n::language_name(option));
                    }
                },
            );
            icons::draw(ui, 16.0, Icon::Globe, theme::muted(ui));
        });
    });
    if lang != app.prefs.language {
        app.set_language(lang);
    }
    if let Some(theme_mode) = next_theme {
        app.set_theme(theme_mode);
    }

    let s = app.bundle;
    let avail_w = ui.available_width();
    let avail_h = ui.available_height();
    ui.add_space((avail_h * 0.12).max(20.0));
    ui.horizontal(|ui| {
        let card_w = 420.0_f32.min((avail_w - 24.0).max(300.0));
        ui.add_space(((avail_w - card_w) * 0.5).max(12.0));
        ui.vertical(|ui| {
            ui.set_width(card_w);
            ui.vertical_centered(|ui| {
                widgets::brand_mark(ui, 56.0);
                ui.add_space(10.0);
                ui.label(
                    RichText::new(s.get("appName"))
                        .font(fonts::semibold(26.0))
                        .color(theme::PRIMARY),
                );
                ui.label(
                    RichText::new(s.get("tagline"))
                        .color(theme::muted(ui))
                        .size(13.5),
                );
            });
            ui.add_space(18.0);

            let mut submit = false;
            let mut open_setup = false;
            widgets::card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new(s.get("login")).font(fonts::semibold(19.0)));
                ui.label(
                    RichText::new(s.get("loginHint"))
                        .color(theme::muted(ui))
                        .size(13.0),
                );
                ui.add_space(14.0);

                widgets::field_label(ui, s.get("username"));
                let username = widgets::text_input(
                    ui,
                    &mut app.login.username,
                    s.get("username"),
                    f32::INFINITY,
                );
                ui.add_space(10.0);
                widgets::field_label(ui, s.get("password"));
                let password = widgets::password_input(
                    ui,
                    &mut app.login.password,
                    s.get("password"),
                    f32::INFINITY,
                );
                let enter =
                    password.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if enter || username.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }

                if let Some(err) = &app.login.error {
                    ui.add_space(10.0);
                    widgets::error_banner(ui, err);
                }

                ui.add_space(14.0);
                let width = ui.available_width();
                let enabled = !app.login.busy
                    && !app.login.username.trim().is_empty()
                    && !app.login.password.is_empty();
                if widgets::primary_button_wide(ui, None, s.get("login"), enabled, width, 40.0)
                    .clicked()
                {
                    submit = true;
                }
                if app.login.busy {
                    ui.add_space(8.0);
                    widgets::loading_row(ui, s.get("loading"));
                }
                ui.add_space(10.0);
                ui.vertical_centered(|ui| {
                    if ui.link(s.get("firstRun")).clicked() {
                        open_setup = true;
                    }
                });
            });

            if submit && !app.login.busy {
                let username = app.login.username.trim().to_string();
                let password = app.login.password.clone();
                if !username.is_empty() && !password.is_empty() {
                    app.login.busy = true;
                    app.login.error = None;
                    app.send(Command::Login { username, password });
                }
            }
            if open_setup {
                open_first_run(app);
            }
        });
    });
}

/// Open the setup wizard if the current database still has no accounts.
fn open_first_run(app: &mut AppState) {
    let no_users = app
        .backend
        .as_ref()
        .and_then(|backend| backend.store.user_count().ok())
        .map(|count| count == 0)
        .unwrap_or(false);
    if no_users {
        app.setup.step = 0;
        app.setup.notice = None;
        app.screen = Screen::Setup;
    } else {
        let text = app.bundle.get("setupAlreadyDone");
        app.toast(text, false);
    }
}
