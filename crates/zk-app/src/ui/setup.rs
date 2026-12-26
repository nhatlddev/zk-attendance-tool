//! First-run setup wizard matching the web dashboard: brand mark,
//! numbered Ant Design step indicator, selectable SQLite/PostgreSQL option
//! cards, first admin account, and completion screen.

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Sense, Stroke};
use zk_api::application::dto::DatabaseChoiceRequest;
use zk_core::{Language, ThemeMode};
use zk_store::BackendKind;

use super::icons::{self, Icon};
use super::widgets;
use crate::backend::Command;
use crate::fonts;
use crate::i18n;
use crate::state::{AppState, Notice, SetupUi};
use crate::theme;

const STEPS: [&str; 4] = [
    "setupStepWelcome",
    "setupStepDatabase",
    "setupStepAdmin",
    "setupStepDone",
];

/// Draw the wizard.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let avail_w = ui.available_width();
    let card_w = 720.0_f32.min((avail_w - 24.0).max(320.0));
    ui.add_space(32.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail_w - card_w) * 0.5).max(12.0));
        ui.vertical(|ui| {
            ui.set_width(card_w);
            ui.horizontal(|ui| {
                widgets::brand_mark(ui, 42.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new(s.get("appName"))
                            .font(fonts::semibold(22.0))
                            .color(theme::PRIMARY),
                    );
                    ui.label(
                        RichText::new(s.get("tagline"))
                            .size(13.0)
                            .color(theme::muted(ui)),
                    );
                });
            });
            ui.add_space(18.0);
            step_indicator(ui, app.setup.step, s);
            ui.add_space(16.0);
            widgets::card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(410.0);
                match app.setup.step {
                    0 => step_welcome(app, ui),
                    1 => step_database(app, ui),
                    2 => step_admin(app, ui),
                    _ => step_done(app, ui),
                }
            });
        });
    });
}

/// Numbered Ant Design step indicator with checkmarks on completed steps.
fn step_indicator(ui: &mut egui::Ui, current: usize, s: i18n::Bundle) {
    let dark = ui.visuals().dark_mode;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (index, key) in STEPS.iter().enumerate() {
            let done = index < current;
            let active = index == current;
            let (circle_fill, circle_stroke, num_col) = if done {
                (
                    theme::PRIMARY.gamma_multiply(0.14),
                    Stroke::new(1.2_f32, theme::PRIMARY),
                    theme::PRIMARY,
                )
            } else if active {
                (theme::PRIMARY, Stroke::NONE, Color32::WHITE)
            } else {
                (
                    Color32::TRANSPARENT,
                    Stroke::new(1.0_f32, theme::input_border_dark(dark)),
                    theme::muted_dark(dark),
                )
            };
            let (r, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 13.0, circle_fill);
            if circle_stroke != Stroke::NONE {
                ui.painter().circle_stroke(r.center(), 12.5, circle_stroke);
            }
            if done {
                icons::paint(ui.painter(), r.shrink(6.0), Icon::Check, theme::PRIMARY);
            } else {
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    (index + 1).to_string(),
                    fonts::semibold(12.5),
                    num_col,
                );
            }
            let text_col = if active {
                ui.visuals().text_color()
            } else if done {
                theme::PRIMARY
            } else {
                theme::muted_dark(dark)
            };
            ui.label(
                RichText::new(s.get(key))
                    .font(if active {
                        fonts::semibold(13.5)
                    } else {
                        egui::FontId::new(13.5, egui::FontFamily::Proportional)
                    })
                    .color(text_col),
            );
            if index + 1 < STEPS.len() {
                let (line_r, _) = ui.allocate_exact_size(egui::vec2(24.0, 12.0), Sense::hover());
                let line_col = if done {
                    theme::PRIMARY
                } else {
                    theme::border_dark(dark)
                };
                ui.painter().line_segment(
                    [
                        egui::pos2(line_r.left(), line_r.center().y),
                        egui::pos2(line_r.right(), line_r.center().y),
                    ],
                    Stroke::new(1.5_f32, line_col),
                );
            }
        }
    });
}

fn step_welcome(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let mut lang = app.prefs.language;
    ui.horizontal(|ui| {
        icons::draw(ui, 16.0, Icon::Globe, theme::muted(ui));
        widgets::form_label(ui, s.get("languageLabel"));
        widgets::combo_box(
            ui,
            "setup_language",
            160.0,
            i18n::language_name(lang),
            |ui| {
                for option in Language::ALL {
                    ui.selectable_value(&mut lang, option, i18n::language_name(option));
                }
            },
        );
    });
    if lang != app.prefs.language {
        app.set_language(lang);
    }
    let s = app.bundle;
    let is_dark = ui.visuals().dark_mode;
    let mut next_theme: Option<ThemeMode> = None;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let icon = if is_dark { Icon::Moon } else { Icon::Sun };
        icons::draw(ui, 16.0, icon, theme::muted(ui));
        widgets::form_label(ui, s.get("themeLabel"));
        if !is_dark {
            let _ = widgets::primary_button(ui, Some(Icon::Sun), s.get("light"), true);
        } else if widgets::default_button(ui, Some(Icon::Sun), s.get("light"), true).clicked() {
            next_theme = Some(ThemeMode::Light);
        }
        if is_dark {
            let _ = widgets::primary_button(ui, Some(Icon::Moon), s.get("dark"), true);
        } else if widgets::default_button(ui, Some(Icon::Moon), s.get("dark"), true).clicked() {
            next_theme = Some(ThemeMode::Dark);
        }
    });
    if let Some(theme_mode) = next_theme {
        app.set_theme(theme_mode);
    }

    ui.add_space(22.0);
    ui.label(RichText::new(s.get("setupWelcomeTitle")).font(fonts::semibold(22.0)));
    ui.add_space(6.0);
    ui.label(
        RichText::new(s.get("setupWelcomeHint"))
            .size(14.0)
            .color(theme::muted(ui)),
    );
    ui.add_space(28.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if widgets::primary_button_wide(
            ui,
            Some(Icon::ChevronRight),
            s.get("setupNext"),
            true,
            150.0,
            36.0,
        )
        .clicked()
        {
            app.setup.step = 1;
            app.setup.notice = None;
        }
    });
}

/// Selectable database option card matching `.db-option` / `.db-option-selected`.
fn db_option_card(ui: &mut egui::Ui, width: f32, selected: bool, title: &str, hint: &str) -> bool {
    let dark = ui.visuals().dark_mode;
    let height = 78.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_responsive(resp.id, !selected && resp.hovered());
        let fill = if selected {
            theme::PRIMARY.gamma_multiply(0.08)
        } else if hover_t > 0.01 {
            theme::row_hover_bg(dark).gamma_multiply(hover_t)
        } else {
            theme::card_bg_dark(dark)
        };
        let stroke_col = if selected {
            theme::PRIMARY
        } else if resp.hovered() {
            theme::PRIMARY_HOVER.gamma_multiply(0.65)
        } else {
            theme::input_border_dark(dark)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(10), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, stroke_col),
            egui::StrokeKind::Inside,
        );
        icons::paint(
            painter,
            egui::Rect::from_center_size(
                egui::pos2(rect.left() + 26.0, rect.center().y),
                egui::vec2(22.0, 22.0),
            ),
            Icon::Database,
            if selected {
                theme::PRIMARY
            } else {
                theme::muted_dark(dark)
            },
        );
        let max_w = (rect.width() - 60.0).max(40.0);
        let t_gal = painter.layout_no_wrap(
            title.to_string(),
            fonts::semibold(14.5),
            ui.visuals().text_color(),
        );
        let h_gal = painter.layout(
            widgets::truncate(hint, 64),
            egui::FontId::new(12.0, egui::FontFamily::Proportional),
            theme::muted_dark(dark),
            max_w,
        );
        let y0 = rect.center().y - (t_gal.size().y + 3.0 + h_gal.size().y) * 0.5;
        painter.galley(
            egui::pos2(rect.left() + 48.0, y0),
            t_gal.clone(),
            ui.visuals().text_color(),
        );
        painter.galley(
            egui::pos2(rect.left() + 48.0, y0 + t_gal.size().y + 3.0),
            h_gal,
            theme::muted_dark(dark),
        );
    }
    resp.clicked()
}

fn step_database(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let mut command: Option<Command> = None;
    {
        let setup = &mut app.setup;
        ui.label(RichText::new(s.get("setupDbTitle")).font(fonts::semibold(20.0)));
        ui.add_space(4.0);
        ui.label(
            RichText::new(s.get("setupDbHint"))
                .size(14.0)
                .color(theme::muted(ui)),
        );
        ui.add_space(10.0);

        if let Some(info) = setup.db_info.clone() {
            let backend = backend_label(info.backend, s);
            let source = source_label(info.source.as_str(), s);
            ui.label(
                RichText::new(s.tf(
                    "setupDbCurrent",
                    &[("backend", backend), ("source", source)],
                ))
                .size(13.0)
                .color(theme::muted(ui)),
            );
            ui.add_space(8.0);

            if info.locked {
                widgets::notice_banner(
                    ui,
                    &s.tf("setupDbLockedHint", &[("backend", backend)]),
                    false,
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if widgets::default_button(
                        ui,
                        Some(Icon::ChevronLeft),
                        s.get("setupBack"),
                        true,
                    )
                    .clicked()
                    {
                        setup.step = 0;
                    }
                    if widgets::primary_button_wide(
                        ui,
                        Some(Icon::ChevronRight),
                        s.get("setupNext"),
                        true,
                        140.0,
                        36.0,
                    )
                    .clicked()
                    {
                        setup.notice = None;
                        setup.step = 2;
                    }
                });
                return;
            }
        }

        let opt_w = ((ui.available_width() - 12.0) * 0.5).max(160.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if db_option_card(
                ui,
                opt_w,
                setup.backend == "sqlite",
                s.get("databaseSqlite"),
                s.get("setupDbSqliteHint"),
            ) {
                setup.backend = "sqlite".to_string();
            }
            if db_option_card(
                ui,
                opt_w,
                setup.backend == "postgres",
                s.get("databasePostgres"),
                s.get("setupDbPostgresHint"),
            ) {
                setup.backend = "postgres".to_string();
            }
        });
        ui.add_space(12.0);

        if setup.backend == "sqlite" {
            widgets::field_label(ui, s.get("setupDbPath"));
            widgets::text_input(
                ui,
                &mut setup.sqlite_path,
                "./zk-attendance.db",
                f32::INFINITY,
            );
            ui.label(
                RichText::new(s.get("setupDbPathHint"))
                    .size(12.0)
                    .color(theme::muted(ui)),
            );
        } else {
            egui::Grid::new("setup_pg_grid")
                .num_columns(2)
                .spacing([12.0, 10.0])
                .show(ui, |ui| {
                    ui.label(s.get("setupDbHost"));
                    widgets::text_input(ui, &mut setup.pg_host, "localhost", 380.0);
                    ui.end_row();
                    ui.label(s.get("port"));
                    widgets::text_input(ui, &mut setup.pg_port, "5432", 110.0);
                    ui.end_row();
                    ui.label(s.get("setupDbName"));
                    widgets::text_input(ui, &mut setup.pg_database, s.get("setupDbName"), 380.0);
                    ui.end_row();
                    ui.label(s.get("username"));
                    widgets::text_input(ui, &mut setup.pg_username, s.get("username"), 380.0);
                    ui.end_row();
                    ui.label(s.get("password"));
                    widgets::password_input(ui, &mut setup.pg_password, s.get("password"), 380.0);
                    ui.end_row();
                    ui.label(s.get("setupDbSslMode"));
                    widgets::combo_box(
                        ui,
                        "setup_pg_sslmode",
                        160.0,
                        sslmode_label(&setup.pg_sslmode, s),
                        |ui| {
                            for (value, key) in [
                                ("disable", "setupDbSslDisable"),
                                ("prefer", "setupDbSslPrefer"),
                                ("require", "setupDbSslRequire"),
                            ] {
                                ui.selectable_value(
                                    &mut setup.pg_sslmode,
                                    value.to_string(),
                                    s.get(key),
                                );
                            }
                        },
                    );
                    ui.end_row();
                });
        }

        if let Some(notice) = &setup.notice {
            ui.add_space(10.0);
            widgets::notice_banner(ui, &notice.text, notice.error);
        }

        ui.add_space(16.0);
        let busy = setup.testing || setup.selecting;
        ui.horizontal(|ui| {
            if widgets::default_button(ui, Some(Icon::ChevronLeft), s.get("setupBack"), !busy)
                .clicked()
            {
                setup.notice = None;
                setup.step = 0;
            }
            if widgets::default_button(ui, Some(Icon::Plug), s.get("setupDbTest"), !busy).clicked()
            {
                match database_request(setup, s) {
                    Ok(request) => {
                        setup.notice = None;
                        setup.testing = true;
                        command = Some(Command::TestDatabase(request));
                    }
                    Err(err) => {
                        setup.notice = Some(Notice {
                            error: true,
                            text: err,
                        });
                    }
                }
            }
            if widgets::primary_button_wide(
                ui,
                Some(Icon::ChevronRight),
                s.get("setupNext"),
                !busy,
                140.0,
                36.0,
            )
            .clicked()
            {
                match database_request(setup, s) {
                    Ok(request) => {
                        setup.notice = None;
                        setup.selecting = true;
                        command = Some(Command::SelectDatabase(request));
                    }
                    Err(err) => {
                        setup.notice = Some(Notice {
                            error: true,
                            text: err,
                        });
                    }
                }
            }
            if busy {
                ui.spinner();
                ui.label(
                    RichText::new(s.get("working"))
                        .size(13.0)
                        .color(theme::muted(ui)),
                );
            }
        });
    }
    if let Some(command) = command {
        app.send(command);
    }
}

fn step_admin(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let mut command: Option<Command> = None;
    {
        let setup = &mut app.setup;
        ui.label(RichText::new(s.get("createAdmin")).font(fonts::semibold(20.0)));
        ui.add_space(4.0);
        ui.label(
            RichText::new(s.get("setupHint"))
                .size(14.0)
                .color(theme::muted(ui)),
        );
        ui.add_space(14.0);

        egui::Grid::new("setup_admin_grid")
            .num_columns(2)
            .spacing([12.0, 10.0])
            .show(ui, |ui| {
                ui.label(s.get("username"));
                widgets::text_input(ui, &mut setup.username, s.get("username"), 360.0);
                ui.end_row();
                ui.label(s.get("password"));
                widgets::password_input(ui, &mut setup.password, s.get("password"), 360.0);
                ui.end_row();
                ui.label(s.get("setupConfirmPassword"));
                widgets::password_input(
                    ui,
                    &mut setup.confirm,
                    s.get("setupConfirmPassword"),
                    360.0,
                );
                ui.end_row();
            });
        ui.add_space(4.0);
        ui.label(
            RichText::new(s.get("setupUsernameHint"))
                .size(12.0)
                .color(theme::muted(ui)),
        );
        ui.label(
            RichText::new(s.get("setupPasswordHint"))
                .size(12.0)
                .color(theme::muted(ui)),
        );
        if !setup.password.is_empty() {
            let strength = password_strength(&setup.password);
            let (key, color, fraction) = match strength {
                0 => ("setupStrengthWeak", theme::DANGER, 0.34_f32),
                1 => ("setupStrengthMedium", theme::WARNING, 0.67_f32),
                _ => ("setupStrengthStrong", theme::SUCCESS, 1.0_f32),
            };
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(220.0)
                        .desired_height(8.0)
                        .corner_radius(CornerRadius::same(4))
                        .fill(color),
                );
                ui.label(RichText::new(s.get(key)).size(12.0).color(color));
            });
        }

        if let Some(notice) = &setup.notice {
            ui.add_space(10.0);
            widgets::notice_banner(ui, &notice.text, notice.error);
        }

        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if widgets::default_button(
                ui,
                Some(Icon::ChevronLeft),
                s.get("setupBack"),
                !setup.creating,
            )
            .clicked()
            {
                setup.notice = None;
                setup.step = 1;
            }
            if widgets::primary_button_wide(
                ui,
                Some(Icon::Check),
                s.get("createAdmin"),
                !setup.creating,
                170.0,
                36.0,
            )
            .clicked()
            {
                let username = setup.username.trim().to_string();
                if let Some(err) = validate_admin(&username, &setup.password, &setup.confirm, s) {
                    setup.notice = Some(Notice {
                        error: true,
                        text: err,
                    });
                } else {
                    setup.notice = None;
                    setup.creating = true;
                    command = Some(Command::SetupAdmin {
                        username,
                        password: setup.password.clone(),
                    });
                }
            }
            if setup.creating {
                ui.spinner();
                ui.label(
                    RichText::new(s.get("working"))
                        .size(13.0)
                        .color(theme::muted(ui)),
                );
            }
        });
    }
    if let Some(command) = command {
        app.send(command);
    }
}

fn step_done(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let username = if app.setup.created_username.is_empty() {
        app.session
            .as_ref()
            .map(|session| session.principal.actor.clone())
            .unwrap_or_default()
    } else {
        app.setup.created_username.clone()
    };
    let describe = app.setup.selected_describe.clone();
    let (badge_rect, _) = ui.allocate_exact_size(egui::vec2(58.0, 58.0), Sense::hover());
    ui.painter().circle_filled(
        badge_rect.center(),
        29.0,
        theme::SUCCESS.gamma_multiply(0.15),
    );
    icons::paint(
        ui.painter(),
        badge_rect.shrink(14.0),
        Icon::Check,
        theme::SUCCESS,
    );
    ui.add_space(10.0);
    ui.label(RichText::new(s.get("setupDoneTitle")).font(fonts::semibold(22.0)));
    ui.add_space(6.0);
    ui.label(
        RichText::new(s.get("setupDoneHint"))
            .size(14.0)
            .color(theme::muted(ui)),
    );
    ui.add_space(14.0);
    egui::Frame::new()
        .fill(theme::table_head_bg(ui))
        .stroke(Stroke::new(1.0_f32, theme::border(ui)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(format!("{}: {username}", s.get("username")))
                    .font(fonts::semibold(14.0)),
            );
            if !describe.is_empty() {
                ui.label(
                    RichText::new(format!("{}: {}", s.get("databaseBackend"), describe))
                        .color(theme::muted(ui)),
                );
            }
        });
    ui.add_space(18.0);
    if widgets::primary_button_wide(
        ui,
        Some(Icon::ChevronRight),
        s.get("setupEnter"),
        true,
        190.0,
        38.0,
    )
    .clicked()
    {
        app.enter_dashboard();
    }
}

fn database_request(setup: &SetupUi, s: i18n::Bundle) -> Result<DatabaseChoiceRequest, String> {
    if setup.backend == "postgres" {
        let host = setup.pg_host.trim();
        let database = setup.pg_database.trim();
        let username = setup.pg_username.trim();
        if host.is_empty() || database.is_empty() || username.is_empty() {
            return Err(s.get("setupDbFieldRequired").to_string());
        }
        let port_text = setup.pg_port.trim();
        let port: u16 = if port_text.is_empty() {
            5432
        } else {
            port_text
                .parse()
                .map_err(|_| format!("{}: {}", s.get("port"), s.get("setupDbFieldRequired")))?
        };
        let password = if setup.pg_password.is_empty() {
            None
        } else {
            Some(setup.pg_password.clone())
        };
        Ok(DatabaseChoiceRequest {
            backend: "postgres".to_string(),
            path: None,
            host: Some(host.to_string()),
            port: Some(port),
            database: Some(database.to_string()),
            username: Some(username.to_string()),
            password,
            sslmode: Some(setup.pg_sslmode.clone()),
        })
    } else {
        let path = setup.sqlite_path.trim();
        Ok(DatabaseChoiceRequest {
            backend: "sqlite".to_string(),
            path: if path.is_empty() {
                None
            } else {
                Some(path.to_string())
            },
            host: None,
            port: None,
            database: None,
            username: None,
            password: None,
            sslmode: None,
        })
    }
}

fn validate_admin(
    username: &str,
    password: &str,
    confirm: &str,
    s: i18n::Bundle,
) -> Option<String> {
    if username.is_empty()
        || !username
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'))
    {
        return Some(s.get("setupUsernameHint").to_string());
    }
    if password.chars().count() < 8 {
        return Some(s.get("setupPasswordHint").to_string());
    }
    if password != confirm {
        return Some(s.get("setupPasswordMismatch").to_string());
    }
    None
}

fn password_strength(password: &str) -> u8 {
    let len = password.chars().count();
    if len < 8 {
        return 0;
    }
    let mut classes = 0;
    if password.chars().any(|ch| ch.is_ascii_lowercase()) {
        classes += 1;
    }
    if password.chars().any(|ch| ch.is_ascii_uppercase()) {
        classes += 1;
    }
    if password.chars().any(|ch| ch.is_ascii_digit()) {
        classes += 1;
    }
    if password.chars().any(|ch| !ch.is_ascii_alphanumeric()) {
        classes += 1;
    }
    if len >= 12 && classes >= 3 {
        2
    } else if classes >= 3 || (len >= 10 && classes >= 2) {
        1
    } else {
        0
    }
}

fn backend_label(backend: BackendKind, s: i18n::Bundle) -> &'static str {
    match backend {
        BackendKind::Sqlite => s.get("databaseSqlite"),
        BackendKind::Postgres => s.get("databasePostgres"),
    }
}

fn source_label(source: &str, s: i18n::Bundle) -> &'static str {
    match source {
        "env" => s.get("dbSourceEnv"),
        "config" => s.get("dbSourceConfig"),
        _ => s.get("dbSourceDefault"),
    }
}

fn sslmode_label(mode: &str, s: i18n::Bundle) -> &'static str {
    match mode {
        "disable" => s.get("setupDbSslDisable"),
        "require" => s.get("setupDbSslRequire"),
        _ => s.get("setupDbSslPrefer"),
    }
}
