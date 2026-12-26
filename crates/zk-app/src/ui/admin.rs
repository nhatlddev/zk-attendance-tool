//! Admin page: users, API keys, backup/restore, system info and audit log.

use eframe::egui::{self, RichText, Stroke};
use egui_extras::{Column, TableBuilder};
use zk_store::BackendKind;

use super::icons::{self, Icon};
use super::widgets;
use crate::backend::Command;
use crate::fonts;
use crate::i18n::Bundle;
use crate::state::{
    format_optional, format_timestamp, AdminTab, AppState, ConfirmAction, ConfirmState,
};
use crate::theme;

/// Draw the admin page.
pub fn show(app: &mut AppState, ui: &mut egui::Ui) {
    if !app.is_admin() {
        let s = app.bundle;
        widgets::page_header_with_icon(
            ui,
            Icon::Settings,
            s.get("navAdmin"),
            s.get("adminSub"),
            |_ui| {},
        );
        widgets::error_banner(ui, s.get("viewerReadOnly"));
        return;
    }
    let s = app.bundle;
    let mut refresh = false;
    widgets::page_header_with_icon(
        ui,
        Icon::Settings,
        s.get("navAdmin"),
        s.get("adminSub"),
        |ui| {
            if widgets::default_button(ui, Some(Icon::Refresh), s.get("refresh"), true).clicked() {
                refresh = true;
            }
        },
    );
    if refresh {
        app.load_admin_tab();
    }

    let mut tab = app.admin.tab;
    let tab_items = [
        (AdminTab::Users, Icon::Users, s.get("users")),
        (AdminTab::ApiKeys, Icon::Key, s.get("apiKeys")),
        (AdminTab::Backup, Icon::Database, s.get("backupRestore")),
        (AdminTab::Audit, Icon::Audit, s.get("auditLog")),
    ];
    if widgets::underline_tabs(ui, &mut tab, &tab_items) {
        app.admin.tab = tab;
        app.load_admin_tab();
    }

    match app.admin.tab {
        AdminTab::Users => users_tab(app, ui),
        AdminTab::ApiKeys => api_keys_tab(app, ui),
        AdminTab::Backup => backup_tab(app, ui),
        AdminTab::Audit => audit_tab(app, ui),
    }
}

fn role_combo(ui: &mut egui::Ui, id: &'static str, role: &mut String, s: Bundle) {
    widgets::combo_box(
        ui,
        id,
        124.0,
        if role == "admin" {
            s.get("roleAdmin")
        } else {
            s.get("roleViewer")
        },
        |ui| {
            ui.selectable_value(role, "viewer".to_string(), s.get("roleViewer"));
            ui.selectable_value(role, "admin".to_string(), s.get("roleAdmin"));
        },
    );
}

fn users_tab(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let actor = app
        .session
        .as_ref()
        .map(|session| session.principal.actor.clone())
        .unwrap_or_default();

    // Create user form.
    let mut create = false;
    {
        let admin = &mut app.admin;
        widgets::titled_card_with_icon(ui, Some(Icon::Plus), s.get("createUser"), |ui| {
            ui.horizontal_wrapped(|ui| {
                widgets::form_label(ui, s.get("username"));
                widgets::text_input(ui, &mut admin.new_username, s.get("username"), 195.0);
                widgets::form_label(ui, s.get("password"));
                widgets::password_input(ui, &mut admin.new_password, s.get("password"), 195.0);
                widgets::form_label(ui, s.get("role"));
                role_combo(ui, "new_user_role", &mut admin.new_role, s);
                let enabled = !admin.users_busy
                    && !admin.new_username.trim().is_empty()
                    && !admin.new_password.is_empty();
                if widgets::primary_button(ui, Some(Icon::Plus), s.get("createUser"), enabled)
                    .clicked()
                {
                    create = true;
                }
                if admin.users_busy {
                    ui.spinner();
                }
            });
        });
    }
    if create {
        app.admin.users_busy = true;
        app.send(Command::CreateUser {
            username: app.admin.new_username.trim().to_string(),
            password: app.admin.new_password.clone(),
            role: app.admin.new_role.clone(),
        });
    }
    ui.add_space(12.0);

    if let Some(err) = &app.admin.users_error {
        widgets::error_banner(ui, err);
        ui.add_space(8.0);
    }

    let loading = app.admin.users_loading;
    let busy = app.admin.users_busy;
    let mut delete_user: Option<(i64, String)> = None;
    widgets::titled_card_with_icon(ui, Some(Icon::Users), s.get("users"), |ui| {
        if loading {
            widgets::loading_row(ui, s.get("loading"));
        }
        if app.admin.users.is_empty() {
            if !loading {
                widgets::empty_state(ui, s.get("noData"));
            }
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "admin_users_scroll", 740.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(180.0).at_least(120.0))
                .column(Column::initial(104.0).at_least(80.0))
                .column(Column::initial(164.0).at_least(125.0))
                .column(Column::initial(140.0).at_least(100.0))
                .column(Column::remainder().at_least(110.0))
                .header(head_h, |mut header| {
                    for key in ["colName", "role", "createdAt", "createdBy", "colActions"] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, app.admin.users.len(), |mut row| {
                        let user = &app.admin.users[row.index()];
                        row.col(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new(&user.username).size(theme::FONT_SM));
                        });
                        row.col(|ui| {
                            widgets::role_badge(ui, user.role, s);
                        });
                        row.col(|ui| {
                            ui.label(
                                RichText::new(format_timestamp(&user.created_at))
                                    .color(theme::muted(ui))
                                    .size(13.0),
                            );
                        });
                        row.col(|ui| {
                            ui.label(&user.created_by);
                        });
                        row.col(|ui| {
                            let is_self = user.username == actor;
                            if widgets::danger_small_button(ui, s.get("delete"), !busy && !is_self)
                                .clicked()
                            {
                                delete_user = Some((user.id, user.username.clone()));
                            }
                        });
                    });
                });
        });
    });
    if let Some((id, username)) = delete_user {
        app.confirm = Some(ConfirmState {
            title: s.get("confirmDelete").to_string(),
            body: format!("{}: {}", s.get("delete"), username),
            ok_label: s.get("delete").to_string(),
            action: ConfirmAction::DeleteUser { id },
        });
    }
}

fn api_keys_tab(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;

    // Highlighted one-time key banner.
    if let Some(key) = app.admin.shown_key.clone() {
        let mut dismiss = false;
        let mut show_copy = false;
        egui::Frame::new()
            .fill(theme::WARNING.gamma_multiply(0.08))
            .stroke(Stroke::new(1.0_f32, theme::WARNING.gamma_multiply(0.45)))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    icons::draw(ui, 16.0, Icon::Warning, theme::WARNING);
                    ui.label(
                        RichText::new(s.get("keyShownOnce"))
                            .font(fonts::semibold(14.0))
                            .color(theme::WARNING),
                    );
                });
                ui.add_space(6.0);
                let mut display = key.clone();
                widgets::monospace_input(ui, &mut display, ui.available_width() - 8.0);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, Some(Icon::Copy), s.get("copy"), true).clicked()
                    {
                        show_copy = true;
                    }
                    if widgets::default_button(ui, None, s.get("cancel"), true).clicked() {
                        dismiss = true;
                    }
                });
            });
        if show_copy {
            ui.ctx().copy_text(key);
            let text = s.get("keyCopied");
            app.toast(text, false);
        }
        if dismiss {
            app.admin.shown_key = None;
        }
        ui.add_space(12.0);
    }

    // Create key form.
    let mut create = false;
    {
        let admin = &mut app.admin;
        widgets::titled_card_with_icon(ui, Some(Icon::Plus), s.get("createKey"), |ui| {
            ui.horizontal_wrapped(|ui| {
                widgets::form_label(ui, s.get("keyName"));
                widgets::text_input(ui, &mut admin.key_name, s.get("keyName"), 230.0);
                widgets::form_label(ui, s.get("role"));
                role_combo(ui, "new_key_role", &mut admin.key_role, s);
                let enabled = !admin.keys_busy && !admin.key_name.trim().is_empty();
                if widgets::primary_button(ui, Some(Icon::Key), s.get("createKey"), enabled)
                    .clicked()
                {
                    create = true;
                }
                if admin.keys_busy {
                    ui.spinner();
                }
            });
        });
    }
    if create {
        app.admin.keys_busy = true;
        app.send(Command::CreateApiKey {
            name: app.admin.key_name.trim().to_string(),
            role: app.admin.key_role.clone(),
        });
    }
    ui.add_space(12.0);

    if let Some(err) = &app.admin.keys_error {
        widgets::error_banner(ui, err);
        ui.add_space(8.0);
    }

    let loading = app.admin.keys_loading;
    let busy = app.admin.keys_busy;
    let mut revoke: Option<(i64, String)> = None;
    widgets::titled_card_with_icon(ui, Some(Icon::Key), s.get("apiKeys"), |ui| {
        if loading {
            widgets::loading_row(ui, s.get("loading"));
        }
        if app.admin.api_keys.is_empty() {
            if !loading {
                widgets::empty_state(ui, s.get("noData"));
            }
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "api_keys_table_scroll", 860.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(180.0).at_least(110.0))
                .column(Column::initial(96.0).at_least(74.0))
                .column(Column::initial(160.0).at_least(120.0))
                .column(Column::initial(160.0).at_least(120.0))
                .column(Column::initial(104.0).at_least(84.0))
                .column(Column::remainder().at_least(100.0))
                .header(head_h, |mut header| {
                    for key in [
                        "colName",
                        "role",
                        "createdAt",
                        "lastUsed",
                        "colStatus",
                        "colActions",
                    ] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, app.admin.api_keys.len(), |mut row| {
                        let key = &app.admin.api_keys[row.index()];
                        row.col(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new(&key.name).size(theme::FONT_SM));
                        });
                        row.col(|ui| {
                            widgets::role_badge(ui, key.role, s);
                        });
                        row.col(|ui| {
                            ui.label(
                                RichText::new(format_timestamp(&key.created_at))
                                    .color(theme::muted(ui))
                                    .size(13.0),
                            );
                        });
                        row.col(|ui| {
                            ui.label(
                                RichText::new(format_optional(key.last_used_at.as_deref()))
                                    .color(theme::muted(ui))
                                    .size(13.0),
                            );
                        });
                        row.col(|ui| {
                            if key.revoked {
                                widgets::status_badge(ui, s.get("revoked"), theme::DANGER);
                            } else {
                                widgets::status_badge(ui, s.get("active"), theme::SUCCESS);
                            }
                        });
                        row.col(|ui| {
                            if !key.revoked
                                && widgets::danger_small_button(ui, s.get("revoke"), !busy)
                                    .clicked()
                            {
                                revoke = Some((key.id, key.name.clone()));
                            }
                        });
                    });
                });
        });
    });
    if let Some((id, name)) = revoke {
        app.confirm = Some(ConfirmState {
            title: s.get("revoke").to_string(),
            body: format!("{}: {name}", s.get("revoke")),
            ok_label: s.get("revoke").to_string(),
            action: ConfirmAction::RevokeKey { id },
        });
    }
}

fn backup_tab(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let system_loading = app.admin.system_loading;
    let system_error = app.admin.system_error.clone();
    let has_system = app.admin.system.is_some();
    let is_postgres = matches!(
        &app.admin.system,
        Some(info) if info.database_backend == BackendKind::Postgres
    );

    widgets::titled_card_with_icon(ui, Some(Icon::Info), s.get("system"), |ui| {
        if system_loading {
            widgets::loading_row(ui, s.get("loading"));
        }
        if let Some(err) = &system_error {
            widgets::error_banner(ui, err);
        }
        match &app.admin.system {
            Some(info) => {
                egui::Grid::new("system_info_grid")
                    .num_columns(4)
                    .spacing([20.0, 10.0])
                    .show(ui, |ui| {
                        widgets::field(ui, s.get("systemVersion"), info.version);
                        widgets::field(
                            ui,
                            s.get("databaseBackend"),
                            backend_label(info.database_backend, s),
                        );
                        ui.end_row();
                        widgets::field(
                            ui,
                            s.get("databaseSource"),
                            source_label(info.database_source.as_str(), s),
                        );
                        widgets::field(
                            ui,
                            s.get("systemSchemaVersion"),
                            &info.schema_version.to_string(),
                        );
                        ui.end_row();
                    });
            }
            None => {
                if !system_loading {
                    widgets::empty_state(ui, s.get("noData"));
                }
            }
        }
    });
    ui.add_space(12.0);

    let mut backup = false;
    let mut choose_restore = false;
    let mut restore_now = false;
    let mut clear_restore_file = false;

    widgets::titled_card_with_icon(ui, Some(Icon::Download), s.get("backup"), |ui| {
        ui.label(
            RichText::new(s.get("backupHint"))
                .size(12.5)
                .color(theme::muted(ui)),
        );
        ui.add_space(10.0);
        if !has_system {
            if system_loading {
                widgets::loading_row(ui, s.get("loading"));
            } else {
                widgets::error_banner(ui, s.get("backupSystemError"));
            }
            return;
        }
        if is_postgres {
            widgets::notice_banner(ui, s.get("backupPostgresHint"), false);
            return;
        }
        if widgets::primary_button(
            ui,
            Some(Icon::Download),
            s.get("backupDownload"),
            !app.admin.backup_busy,
        )
        .clicked()
        {
            backup = true;
        }
        if app.admin.backup_busy {
            ui.add_space(6.0);
            widgets::loading_row(ui, s.get("working"));
        }
    });
    if backup {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let dialog = rfd::FileDialog::new()
            .set_file_name(format!("zk-attendance-backup-{stamp}.db"))
            .add_filter("SQLite database", &["db"]);
        if let Some(path) = dialog.save_file() {
            app.admin.backup_busy = true;
            app.send(Command::BackupDatabase { path });
        }
    }
    ui.add_space(12.0);

    widgets::titled_card_with_icon(ui, Some(Icon::Database), s.get("restoreDatabase"), |ui| {
        ui.label(
            RichText::new(s.get("restoreHint"))
                .size(12.5)
                .color(theme::muted(ui)),
        );
        ui.label(
            RichText::new(s.get("backupRestoreHint"))
                .size(12.5)
                .color(theme::muted(ui)),
        );
        ui.add_space(10.0);
        if !has_system {
            if system_loading {
                widgets::loading_row(ui, s.get("loading"));
            } else {
                widgets::error_banner(ui, s.get("backupSystemError"));
            }
            return;
        }
        if is_postgres {
            widgets::notice_banner(ui, s.get("backupPostgresHint"), false);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if widgets::default_button(
                ui,
                Some(Icon::Database),
                s.get("restoreChooseFile"),
                !app.admin.restore_busy,
            )
            .clicked()
            {
                choose_restore = true;
            }
            if let Some((name, bytes)) = &app.admin.restore_file {
                let text = s.tf("restoreFileSelected", &[("file", name)]);
                widgets::code_pill(ui, &format!("{text} ({} KB)", bytes.len() / 1024));
                if widgets::icon_button(ui, Icon::Close, s.get("cancel")).clicked() {
                    clear_restore_file = true;
                }
            }
        });
        ui.add_space(8.0);
        let can_restore = app.admin.restore_file.is_some() && !app.admin.restore_busy;
        if widgets::danger_button(ui, Some(Icon::Warning), s.get("restoreNow"), can_restore)
            .clicked()
        {
            restore_now = true;
        }
        if app.admin.restore_busy {
            ui.add_space(6.0);
            widgets::loading_row(ui, s.get("working"));
        }
    });
    if clear_restore_file {
        app.admin.restore_file = None;
    }
    if choose_restore {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("SQLite database", &["db"])
            .pick_file()
        {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            match std::fs::read(&path) {
                Ok(bytes) => {
                    app.admin.restore_file = Some((name, bytes));
                }
                Err(err) => {
                    app.toast(format!("{name}: {err}"), true);
                }
            }
        }
    }
    if restore_now {
        app.confirm = Some(ConfirmState {
            title: s.get("restoreDatabase").to_string(),
            body: s.get("restoreConfirm").to_string(),
            ok_label: s.get("restoreNow").to_string(),
            action: ConfirmAction::RestoreBackup,
        });
    }
}

fn audit_tab(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    if let Some(err) = &app.admin.audit_error {
        widgets::error_banner(ui, err);
        ui.add_space(8.0);
    }
    let loading = app.admin.audit_loading;
    let total = app.admin.audit_total;
    let mut pager_page = app.admin.audit_page;
    let mut page_changed = false;
    widgets::titled_card_with_icon(ui, Some(Icon::Audit), s.get("auditLog"), |ui| {
        ui.label(
            RichText::new(s.tf("paginationTotal", &[("total", &total.to_string())]))
                .size(12.5)
                .color(theme::muted(ui)),
        );
        if loading {
            widgets::loading_row(ui, s.get("loading"));
        }
        if app.admin.audit.is_empty() {
            if !loading {
                widgets::empty_state(ui, s.get("noData"));
            }
            return;
        }
        let row_h = widgets::row_height(ui);
        let head_h = widgets::header_height(ui);
        widgets::table_scroll(ui, "audit_log_scroll", 780.0, |ui| {
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(164.0).at_least(130.0))
                .column(Column::initial(130.0).at_least(90.0))
                .column(Column::initial(180.0).at_least(125.0))
                .column(Column::remainder().at_least(200.0))
                .header(head_h, |mut header| {
                    for key in ["colTime", "colActor", "colAction", "colDetail"] {
                        header.col(|ui| {
                            widgets::table_header(ui, s.get(key));
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_h, app.admin.audit.len(), |mut row| {
                        let entry = &app.admin.audit[row.index()];
                        row.col(|ui| {
                            ui.add_space(8.0);
                            ui.monospace(format_timestamp(&entry.ts));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&entry.actor).size(theme::FONT_SM));
                        });
                        row.col(|ui| {
                            widgets::code_pill(ui, &entry.action);
                        });
                        row.col(|ui| {
                            let detail = widgets::truncate(&entry.detail, 70);
                            ui.label(detail).on_hover_text(&entry.detail);
                        });
                    });
                });
        });
        ui.add_space(8.0);
        if widgets::pager(
            ui,
            &mut pager_page,
            app.admin.audit_page_size,
            app.admin.audit_total,
            s,
            loading,
        ) {
            page_changed = true;
        }
    });
    if page_changed {
        app.admin.audit_page = pager_page;
        app.admin.audit_loading = true;
        app.refresh_audit();
    }
}

fn backend_label(backend: BackendKind, s: Bundle) -> &'static str {
    match backend {
        BackendKind::Sqlite => s.get("databaseSqlite"),
        BackendKind::Postgres => s.get("databasePostgres"),
    }
}

fn source_label(source: &str, s: Bundle) -> &'static str {
    match source {
        "env" => s.get("dbSourceEnv"),
        "config" => s.get("dbSourceConfig"),
        _ => s.get("dbSourceDefault"),
    }
}
