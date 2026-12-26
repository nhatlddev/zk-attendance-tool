//! Desktop application state, event handling and UI actions.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local};
use eframe::egui;
use serde::{Deserialize, Serialize};
use zk_api::application::daily::DailyAttendanceRow;
use zk_api::application::dto::{
    AccountDto, ApiKeyDto, AutoLiveStatusResponse, OverviewResponse, SystemInfoResponse,
};
use zk_api::application::jobs::JobSnapshot;
use zk_core::{Language, ThemeMode};
use zk_store::{
    AuditEntry, BackendKind, DeviceStatusEvent, Employee, MonthlySummaryRow, StoredAttendance,
    StoredDevice,
};

use crate::backend::{is_admin, Command, Event, LiveItem, Session};
use crate::i18n::{self, Bundle};
use crate::theme;

/// Persisted UI preferences (small file next to the executable).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    pub language: Language,
    pub theme: ThemeMode,
    pub sidebar_collapsed: bool,
}

fn prefs_path() -> PathBuf {
    PathBuf::from("zk-app-ui.json")
}

fn load_prefs() -> UiPrefs {
    std::fs::read_to_string(prefs_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_prefs(prefs: &UiPrefs) {
    if let Ok(text) = serde_json::to_string_pretty(prefs) {
        let _ = std::fs::write(prefs_path(), text);
    }
}

/// Top-level screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Boot,
    Fatal,
    Setup,
    Login,
    Dashboard,
}

/// Dashboard page (sidebar navigation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Devices,
    Live,
    Attendance,
    Employees,
    Admin,
}

impl Page {
    /// Sidebar title i18n key.
    pub fn title_key(self) -> &'static str {
        match self {
            Self::Overview => "navOverview",
            Self::Devices => "navDevices",
            Self::Live => "navLive",
            Self::Attendance => "navAttendance",
            Self::Employees => "navEmployees",
            Self::Admin => "navAdmin",
        }
    }
}

/// Small non-persistent inline notice.
#[derive(Debug, Clone)]
pub struct Notice {
    pub error: bool,
    pub text: String,
}

/// Database info from the setup-status endpoint.
#[derive(Debug, Clone)]
pub struct DbInfo {
    pub needs_setup: bool,
    pub backend: BackendKind,
    pub source: zk_api::config::DatabaseSource,
    pub locked: bool,
}

/// First-run wizard state.
#[derive(Debug, Clone)]
pub struct SetupUi {
    pub step: usize,
    pub backend: String,
    pub sqlite_path: String,
    pub pg_host: String,
    pub pg_port: String,
    pub pg_database: String,
    pub pg_username: String,
    pub pg_password: String,
    pub pg_sslmode: String,
    pub username: String,
    pub password: String,
    pub confirm: String,
    pub testing: bool,
    pub selecting: bool,
    pub creating: bool,
    pub notice: Option<Notice>,
    pub db_info: Option<DbInfo>,
    pub selected_backend: BackendKind,
    pub selected_describe: String,
    pub created_username: String,
}

impl Default for SetupUi {
    fn default() -> Self {
        Self {
            step: 0,
            backend: "sqlite".to_string(),
            sqlite_path: String::new(),
            pg_host: "localhost".to_string(),
            pg_port: "5432".to_string(),
            pg_database: String::new(),
            pg_username: String::new(),
            pg_password: String::new(),
            pg_sslmode: "prefer".to_string(),
            username: String::new(),
            password: String::new(),
            confirm: String::new(),
            testing: false,
            selecting: false,
            creating: false,
            notice: None,
            db_info: None,
            selected_backend: BackendKind::Sqlite,
            selected_describe: String::new(),
            created_username: String::new(),
        }
    }
}

/// Login form state.
#[derive(Debug, Default)]
pub struct LoginUi {
    pub username: String,
    pub password: String,
    pub busy: bool,
    pub error: Option<String>,
}

/// Overview page data.
#[derive(Debug, Default)]
pub struct OverviewUi {
    pub data: Option<OverviewResponse>,
    pub loading: bool,
    pub error: Option<String>,
}

/// Device status-history panel state.
#[derive(Debug)]
pub struct DeviceDetailsUi {
    pub device: StoredDevice,
    pub history: Vec<DeviceStatusEvent>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub loading: bool,
    pub error: Option<String>,
}

impl DeviceDetailsUi {
    pub fn new(device: StoredDevice) -> Self {
        Self {
            device,
            history: Vec::new(),
            total: 0,
            page: 1,
            page_size: 10,
            loading: false,
            error: None,
        }
    }
}

/// Devices page data.
#[derive(Debug)]
pub struct DevicesUi {
    pub list: Vec<StoredDevice>,
    pub loaded: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub range: String,
    pub probe_ip: String,
    pub probe_port: String,
    pub details: Option<DeviceDetailsUi>,
}

impl Default for DevicesUi {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            loaded: false,
            loading: false,
            error: None,
            range: zk_core::net::local_network_cidr()
                .unwrap_or_else(|| "172.16.1.0/24".to_string()),
            probe_ip: String::new(),
            probe_port: "4370".to_string(),
            details: None,
        }
    }
}

/// Live trace page data.
#[derive(Debug)]
pub struct LiveUi {
    pub selected_device: Option<String>,
    pub ip: String,
    pub port: String,
    pub status: String,
    pub active_target: Option<String>,
    pub items: VecDeque<LiveItem>,
    pub error: Option<String>,
}

impl Default for LiveUi {
    fn default() -> Self {
        Self {
            selected_device: None,
            ip: String::new(),
            port: "4370".to_string(),
            status: "idle".to_string(),
            active_target: None,
            items: VecDeque::new(),
            error: None,
        }
    }
}

/// Attendance page tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttendanceTab {
    Records,
    Monthly,
    Daily,
}

/// Attendance explorer state.
#[derive(Debug)]
pub struct AttendanceUi {
    pub tab: AttendanceTab,
    pub from: String,
    pub to: String,
    pub device: Option<String>,
    pub search: String,
    pub records: Vec<StoredAttendance>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub records_loading: bool,
    pub records_error: Option<String>,
    pub month: String,
    pub monthly: Vec<MonthlySummaryRow>,
    pub monthly_loading: bool,
    pub monthly_error: Option<String>,
    pub monthly_selected: Option<String>,
    pub daily_from: String,
    pub daily_to: String,
    pub daily_device: Option<String>,
    pub daily_search: String,
    pub daily_schedule: String,
    pub daily_shift: String,
    pub daily_override: String,
    pub daily_rows: Vec<DailyAttendanceRow>,
    pub daily_total: i64,
    pub daily_page: u32,
    pub daily_page_size: u32,
    pub daily_loading: bool,
    pub daily_error: Option<String>,
    pub export_busy: bool,
}

impl Default for AttendanceUi {
    fn default() -> Self {
        let today = Local::now().date_naive();
        let from = today - chrono::Duration::days(7);
        let first = today.with_day(1).unwrap_or(today);
        Self {
            tab: AttendanceTab::Records,
            from: from.format("%Y-%m-%d").to_string(),
            to: today.format("%Y-%m-%d").to_string(),
            device: None,
            search: String::new(),
            records: Vec::new(),
            total: 0,
            page: 1,
            page_size: 50,
            records_loading: false,
            records_error: None,
            month: today.format("%Y-%m").to_string(),
            monthly: Vec::new(),
            monthly_loading: false,
            monthly_error: None,
            monthly_selected: None,
            daily_from: first.format("%Y-%m-%d").to_string(),
            daily_to: today.format("%Y-%m-%d").to_string(),
            daily_device: None,
            daily_search: String::new(),
            daily_schedule: String::new(),
            daily_shift: String::new(),
            daily_override: String::new(),
            daily_rows: Vec::new(),
            daily_total: 0,
            daily_page: 1,
            daily_page_size: 50,
            daily_loading: false,
            daily_error: None,
            export_busy: false,
        }
    }
}

/// Employees directory state.
#[derive(Debug)]
pub struct EmployeesUi {
    pub search: String,
    pub rows: Vec<Employee>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub loading: bool,
    pub error: Option<String>,
}

impl Default for EmployeesUi {
    fn default() -> Self {
        Self {
            search: String::new(),
            rows: Vec::new(),
            total: 0,
            page: 1,
            page_size: 50,
            loading: false,
            error: None,
        }
    }
}

/// Admin page tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminTab {
    Users,
    ApiKeys,
    Backup,
    Audit,
}

/// Admin page state.
#[derive(Debug)]
pub struct AdminUi {
    pub tab: AdminTab,
    pub users: Vec<AccountDto>,
    pub users_loading: bool,
    pub users_error: Option<String>,
    pub users_busy: bool,
    pub new_username: String,
    pub new_password: String,
    pub new_role: String,
    pub api_keys: Vec<ApiKeyDto>,
    pub keys_loading: bool,
    pub keys_error: Option<String>,
    pub keys_busy: bool,
    pub key_name: String,
    pub key_role: String,
    pub shown_key: Option<String>,
    pub system: Option<SystemInfoResponse>,
    pub system_loading: bool,
    pub system_error: Option<String>,
    pub backup_busy: bool,
    pub restore_busy: bool,
    pub restore_file: Option<(String, Vec<u8>)>,
    pub audit: Vec<AuditEntry>,
    pub audit_total: i64,
    pub audit_page: u32,
    pub audit_page_size: u32,
    pub audit_loading: bool,
    pub audit_error: Option<String>,
}

impl Default for AdminUi {
    fn default() -> Self {
        Self {
            tab: AdminTab::Users,
            users: Vec::new(),
            users_loading: false,
            users_error: None,
            users_busy: false,
            new_username: String::new(),
            new_password: String::new(),
            new_role: "viewer".to_string(),
            api_keys: Vec::new(),
            keys_loading: false,
            keys_error: None,
            keys_busy: false,
            key_name: String::new(),
            key_role: "viewer".to_string(),
            shown_key: None,
            system: None,
            system_loading: false,
            system_error: None,
            backup_busy: false,
            restore_busy: false,
            restore_file: None,
            audit: Vec::new(),
            audit_total: 0,
            audit_page: 1,
            audit_page_size: 50,
            audit_loading: false,
            audit_error: None,
        }
    }
}

/// Toast notification.
#[derive(Debug)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

/// Actions requiring a confirmation dialog.
#[derive(Debug, Clone)]
pub enum ConfirmAction {
    Backfill { ip: String, port: u16 },
    DeleteUser { id: i64 },
    RevokeKey { id: i64 },
    RestoreBackup,
}

/// Pending confirmation dialog.
#[derive(Debug, Clone)]
pub struct ConfirmState {
    pub title: String,
    pub body: String,
    pub ok_label: String,
    pub action: ConfirmAction,
}

/// Whole desktop application state.
pub struct AppState {
    pub ctx: egui::Context,
    pub prefs: UiPrefs,
    pub bundle: Bundle,
    pub backend: Option<Arc<crate::backend::Backend>>,
    pub fatal_error: Option<String>,
    tx: Sender<Command>,
    rx: Receiver<Event>,
    pub screen: Screen,
    pub session: Option<Session>,
    pub setup: SetupUi,
    pub login: LoginUi,
    pub page: Page,
    pub toast: Option<Toast>,
    pub confirm: Option<ConfirmState>,
    pub overview: OverviewUi,
    pub devices: DevicesUi,
    pub auto_live: Option<AutoLiveStatusResponse>,
    pub auto_live_busy: bool,
    pub job: Option<JobSnapshot>,
    pub live: LiveUi,
    pub attendance: AttendanceUi,
    pub employees: EmployeesUi,
    pub admin: AdminUi,
}

impl AppState {
    /// Create the app immediately; the backend database opens on the
    /// worker thread so the window appears without waiting on Postgres.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let prefs = load_prefs();
        crate::fonts::install(&cc.egui_ctx, prefs.language);
        theme::apply(&cc.egui_ctx, prefs.theme);
        let (tx, rx) = crate::backend::spawn_worker(cc.egui_ctx.clone());
        Self {
            ctx: cc.egui_ctx.clone(),
            bundle: i18n::bundle(prefs.language),
            prefs,
            backend: None,
            fatal_error: None,
            tx,
            rx,
            screen: Screen::Boot,
            session: None,
            setup: SetupUi::default(),
            login: LoginUi::default(),
            page: Page::Overview,
            toast: None,
            confirm: None,
            overview: OverviewUi::default(),
            devices: DevicesUi::default(),
            auto_live: None,
            auto_live_busy: false,
            job: None,
            live: LiveUi::default(),
            attendance: AttendanceUi::default(),
            employees: EmployeesUi::default(),
            admin: AdminUi::default(),
        }
    }

    pub fn t(&self, key: &'static str) -> &'static str {
        self.bundle.get(key)
    }

    pub fn tf(&self, key: &'static str, vars: &[(&str, &str)]) -> String {
        self.bundle.tf(key, vars)
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            error,
            at: Instant::now(),
        });
    }

    pub fn set_language(&mut self, language: Language) {
        if self.prefs.language != language {
            self.prefs.language = language;
            self.bundle = i18n::bundle(language);
            crate::fonts::ensure_language(&self.ctx, language);
            save_prefs(&self.prefs);
            self.ctx.request_repaint();
        }
    }

    pub fn set_theme(&mut self, theme_mode: ThemeMode) {
        let current_dark = self.ctx.style().visuals.dark_mode;
        let target_mismatch = match theme_mode {
            ThemeMode::Light => current_dark,
            ThemeMode::Dark => !current_dark,
            ThemeMode::System => false,
        };
        if self.prefs.theme != theme_mode || target_mismatch {
            self.prefs.theme = theme_mode;
            theme::apply(&self.ctx, theme_mode);
            save_prefs(&self.prefs);
            self.ctx.request_repaint();
        }
    }

    pub fn toggle_sidebar(&mut self) {
        self.prefs.sidebar_collapsed = !self.prefs.sidebar_collapsed;
        save_prefs(&self.prefs);
    }

    pub fn is_admin(&self) -> bool {
        self.session.as_ref().is_some_and(is_admin)
    }

    /// Drain worker events and poll tracked work once per frame.
    pub fn on_frame(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(event) => self.handle_event(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        self.poll_job();
        if let Some(toast) = &self.toast {
            if toast.at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }
    }

    /// Enter the dashboard after login/setup and load the first page.
    pub fn enter_dashboard(&mut self) {
        self.screen = Screen::Dashboard;
        self.page = Page::Overview;
        self.overview = OverviewUi::default();
        self.devices = DevicesUi::default();
        self.attendance = AttendanceUi::default();
        self.employees = EmployeesUi::default();
        self.admin = AdminUi::default();
        self.live = LiveUi::default();
        self.job = None;
        self.send(Command::RefreshDevices);
        self.send(Command::RefreshAutoLive);
        self.load_page(self.page);
    }

    /// Navigate to a dashboard page and trigger its data load.
    pub fn go_page(&mut self, page: Page) {
        if page == Page::Admin && !self.is_admin() {
            return;
        }
        self.page = page;
        if page == Page::Live || page == Page::Attendance {
            self.send(Command::RefreshDevices);
        }
        self.load_page(page);
    }

    /// Load the data needed by a page.
    pub fn load_page(&mut self, page: Page) {
        match page {
            Page::Overview => {
                self.overview.loading = true;
                self.send(Command::RefreshOverview);
            }
            Page::Devices => {
                self.devices.loading = true;
                self.send(Command::RefreshDevices);
            }
            Page::Live => {
                self.send(Command::RefreshAutoLive);
            }
            Page::Attendance => self.load_attendance_tab(),
            Page::Employees => {
                self.employees.loading = true;
                self.refresh_employees();
            }
            Page::Admin => self.load_admin_tab(),
        }
    }

    pub fn load_attendance_tab(&mut self) {
        match self.attendance.tab {
            AttendanceTab::Records => self.refresh_attendance(),
            AttendanceTab::Monthly => self.refresh_monthly(),
            AttendanceTab::Daily => self.refresh_daily(),
        }
    }

    pub fn refresh_attendance(&mut self) {
        let command = {
            let ui = &mut self.attendance;
            ui.records_loading = true;
            let offset = ui.page.saturating_sub(1) * ui.page_size;
            Command::RefreshAttendance {
                from: non_empty(&ui.from),
                to: non_empty(&ui.to),
                ip: ui.device.clone().filter(|value| !value.is_empty()),
                search: non_empty(&ui.search),
                limit: ui.page_size,
                offset,
            }
        };
        self.send(command);
    }

    pub fn refresh_monthly(&mut self) {
        self.attendance.monthly_loading = true;
        let month = self.attendance.month.trim().to_string();
        self.send(Command::RefreshMonthly { month });
    }

    pub fn refresh_daily(&mut self) {
        let command = {
            let ui = &mut self.attendance;
            ui.daily_loading = true;
            let offset = ui.daily_page.saturating_sub(1) * ui.daily_page_size;
            Command::RefreshDaily {
                from: non_empty(&ui.daily_from),
                to: non_empty(&ui.daily_to),
                ip: ui.daily_device.clone().filter(|value| !value.is_empty()),
                search: non_empty(&ui.daily_search),
                schedule_type: non_empty(&ui.daily_schedule),
                shift_code: non_empty(&ui.daily_shift),
                override_shift: non_empty(&ui.daily_override),
                limit: ui.daily_page_size,
                offset,
            }
        };
        self.send(command);
    }

    pub fn refresh_employees(&mut self) {
        let ui = &self.employees;
        let offset = ui.page.saturating_sub(1) * ui.page_size;
        self.send(Command::RefreshEmployees {
            search: non_empty(&ui.search),
            limit: ui.page_size,
            offset,
        });
    }

    pub fn load_admin_tab(&mut self) {
        match self.admin.tab {
            AdminTab::Users => {
                self.admin.users_loading = true;
                self.send(Command::RefreshUsers);
            }
            AdminTab::ApiKeys => {
                self.admin.keys_loading = true;
                self.send(Command::RefreshApiKeys);
            }
            AdminTab::Backup => {
                self.admin.system_loading = true;
                self.send(Command::RefreshSystem);
            }
            AdminTab::Audit => {
                self.admin.audit_loading = true;
                self.refresh_audit();
            }
        }
    }

    pub fn refresh_audit(&mut self) {
        let ui = &self.admin;
        let offset = ui.audit_page.saturating_sub(1) * ui.audit_page_size;
        self.send(Command::RefreshAudit {
            limit: ui.audit_page_size,
            offset,
        });
    }

    /// Request the status history page for the open device details panel.
    pub fn load_status_history(&mut self) {
        if let Some(details) = &mut self.devices.details {
            details.loading = true;
            let offset = details.page.saturating_sub(1) * details.page_size;
            let ip = details.device.ip.clone();
            let port = details.device.port;
            let limit = details.page_size;
            self.send(Command::StatusHistory {
                ip,
                port,
                limit,
                offset,
            });
        }
    }

    pub fn logout(&mut self) {
        self.send(Command::Logout);
    }

    pub fn reset_after_logout(&mut self) {
        self.session = None;
        self.overview = OverviewUi::default();
        self.devices = DevicesUi::default();
        self.auto_live = None;
        self.auto_live_busy = false;
        self.job = None;
        self.live = LiveUi::default();
        self.attendance = AttendanceUi::default();
        self.employees = EmployeesUi::default();
        self.admin = AdminUi::default();
        self.confirm = None;
        self.login.password.clear();
        self.login.error = None;
        self.login.busy = false;
    }

    fn poll_job(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        if job.state != "running" {
            return;
        }
        let Some(backend) = &self.backend else {
            return;
        };
        let id = job.id.clone();
        let snapshot = backend.devices.job(&id);
        match snapshot {
            Some(snapshot) if snapshot.state == "running" => {
                self.job = Some(snapshot);
            }
            Some(snapshot) => {
                self.job = None;
                self.finish_job(&snapshot);
            }
            None => self.job = None,
        }
    }

    fn finish_job(&mut self, job: &JobSnapshot) {
        if job.state == "failed" {
            let message = job
                .error
                .clone()
                .unwrap_or_else(|| self.t("error").to_string());
            self.toast(message, true);
        } else {
            let result = job.result.as_ref();
            let text = match job.kind.as_str() {
                "scan" => {
                    let found = result
                        .and_then(|value| value.get("found"))
                        .and_then(|value| value.as_u64())
                        .unwrap_or(0);
                    self.tf("foundDevices", &[("n", &found.to_string())])
                }
                "sync" => {
                    let results = result
                        .and_then(|value| value.get("results"))
                        .and_then(|value| value.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let ok = results
                        .iter()
                        .filter(|entry| entry.get("ok").and_then(|v| v.as_bool()) == Some(true))
                        .count();
                    let total = results.len();
                    let stored: u64 = results
                        .iter()
                        .filter_map(|entry| entry.get("stored").and_then(|v| v.as_u64()))
                        .sum();
                    self.tf(
                        "syncResult",
                        &[
                            ("ok", &ok.to_string()),
                            ("total", &total.to_string()),
                            ("stored", &stored.to_string()),
                        ],
                    )
                }
                "backfill" => {
                    let ok = result
                        .and_then(|value| value.get("ok"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    if !ok {
                        self.toast(
                            result
                                .and_then(|value| value.get("error"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(self.t("error"))
                                .to_string(),
                            true,
                        );
                        self.send(Command::RefreshDevices);
                        self.send(Command::RefreshOverview);
                        self.send(Command::RefreshAutoLive);
                        return;
                    }
                    let downloaded = result
                        .and_then(|value| value.get("downloaded"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let stored = result
                        .and_then(|value| value.get("stored"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    self.tf(
                        "backfillResult",
                        &[
                            ("downloaded", &downloaded.to_string()),
                            ("stored", &stored.to_string()),
                        ],
                    )
                }
                _ => self.t("done").to_string(),
            };
            self.toast(text, false);
        }
        // Device operations can change devices, status histories and records.
        self.send(Command::RefreshDevices);
        self.send(Command::RefreshOverview);
        self.send(Command::RefreshAutoLive);
        if self.page == Page::Attendance {
            self.load_attendance_tab();
        }
        if self.page == Page::Employees {
            self.refresh_employees();
        }
        if self.page == Page::Devices && self.devices.details.is_some() {
            self.load_status_history();
        }
    }

    fn handle_event(&mut self, event: Event) {
        match event {
            Event::BackendReady(Ok(backend)) => {
                self.backend = Some(backend);
                self.send(Command::RefreshSetupStatus);
            }
            Event::BackendReady(Err(err)) => {
                self.screen = Screen::Fatal;
                self.fatal_error = Some(err);
            }
            Event::SetupStatus(Ok(status)) => {
                let info = DbInfo {
                    needs_setup: status.needs_setup,
                    backend: status.database.backend,
                    source: status.database.source,
                    locked: status.database.locked,
                };
                self.setup.backend = match info.backend {
                    BackendKind::Sqlite => "sqlite".to_string(),
                    BackendKind::Postgres => "postgres".to_string(),
                };
                self.setup.db_info = Some(info.clone());
                if info.needs_setup {
                    if matches!(self.screen, Screen::Boot | Screen::Login | Screen::Setup) {
                        self.screen = Screen::Setup;
                    }
                } else if matches!(self.screen, Screen::Boot | Screen::Setup | Screen::Login) {
                    self.screen = Screen::Login;
                }
            }
            Event::SetupStatus(Err(err)) => {
                self.screen = Screen::Fatal;
                self.fatal_error = Some(err);
            }
            Event::DatabaseTested(result) => {
                self.setup.testing = false;
                self.setup.notice = Some(match result {
                    Ok(response) => Notice {
                        error: false,
                        text: format!("{} — {}", self.t("setupDbTestOk"), response.describe),
                    },
                    Err(err) => Notice {
                        error: true,
                        text: format!("{}: {err}", self.t("setupDbTestFail")),
                    },
                });
            }
            Event::DatabaseSelected(result) => {
                self.setup.selecting = false;
                match result {
                    Ok(response) => {
                        self.setup.pg_password.clear();
                        self.setup.notice = None;
                        if response.needs_setup {
                            self.setup.selected_backend = response.backend;
                            self.setup.selected_describe = response.describe;
                            if let Some(info) = &mut self.setup.db_info {
                                info.backend = response.backend;
                                info.source = zk_api::config::DatabaseSource::Config;
                                info.needs_setup = true;
                            }
                            self.setup.step = 2;
                        } else {
                            self.toast(self.t("setupAlreadyDone"), false);
                            self.send(Command::RefreshSetupStatus);
                        }
                    }
                    Err(err) => {
                        self.setup.notice = Some(Notice {
                            error: true,
                            text: err,
                        });
                    }
                }
            }
            Event::SetupAdminDone(result) => {
                self.setup.creating = false;
                match result {
                    Ok(session) => {
                        self.setup.created_username = session.principal.actor.clone();
                        self.setup.password.clear();
                        self.setup.confirm.clear();
                        self.setup.notice = None;
                        self.session = Some(session);
                        self.setup.step = 3;
                    }
                    Err(err) => {
                        self.setup.notice = Some(Notice {
                            error: true,
                            text: err,
                        });
                    }
                }
            }
            Event::LoggedIn(result) => {
                self.login.busy = false;
                match result {
                    Ok(session) => {
                        self.login.password.clear();
                        self.login.error = None;
                        self.session = Some(session);
                        self.enter_dashboard();
                    }
                    Err(err) => {
                        self.login.error = Some(err);
                    }
                }
            }
            Event::LoggedOut(result) => {
                self.reset_after_logout();
                self.screen = Screen::Login;
                self.send(Command::RefreshSetupStatus);
                if let Err(err) = result {
                    self.toast(err, true);
                }
            }
            Event::Overview(result) => {
                self.overview.loading = false;
                match result {
                    Ok(data) => {
                        self.overview.data = Some(data);
                        self.overview.error = None;
                    }
                    Err(err) => self.overview.error = Some(err),
                }
            }
            Event::Devices(result) => {
                self.devices.loading = false;
                match result {
                    Ok(response) => {
                        self.devices.list = response.devices;
                        self.devices.loaded = true;
                        self.devices.error = None;
                    }
                    Err(err) => self.devices.error = Some(err),
                }
            }
            Event::JobStarted(result) => match result {
                Ok(snapshot) => {
                    self.job = Some(snapshot);
                }
                Err(err) => self.toast(err, true),
            },
            Event::AutoLive(result) => {
                self.auto_live_busy = false;
                match result {
                    Ok(status) => {
                        let key = if status.enabled {
                            "autoLiveUpdatedOn"
                        } else {
                            "autoLiveUpdatedOff"
                        };
                        let text = self.bundle.get(key);
                        self.auto_live = Some(status);
                        self.toast(text, false);
                    }
                    Err(err) => self.toast(err, true),
                }
            }
            Event::LiveStarted { ip, port } => {
                self.live.status = "connecting".to_string();
                self.live.active_target = Some(format!("{ip}:{port}"));
                self.live.error = None;
                self.live.items.clear();
            }
            Event::Live(item) => {
                if item.kind == "state" {
                    if let Some(state) = &item.state {
                        self.live.status = state.clone();
                    }
                }
                if self.live.items.len() >= 200 {
                    self.live.items.pop_front();
                }
                self.live.items.push_back(item);
            }
            Event::LiveClosed => {
                self.live.active_target = None;
                self.live.status = "stopped".to_string();
            }
            Event::LiveError(err) => {
                self.live.active_target = None;
                self.live.status = "idle".to_string();
                self.live.error = Some(err.clone());
                self.toast(err, true);
            }
            Event::Attendance(result) => {
                self.attendance.records_loading = false;
                match result {
                    Ok(response) => {
                        self.attendance.total = response.total;
                        self.attendance.records = response.records;
                        self.attendance.records_error = None;
                    }
                    Err(err) => self.attendance.records_error = Some(err),
                }
            }
            Event::Monthly(result) => {
                self.attendance.monthly_loading = false;
                match result {
                    Ok(response) => {
                        self.attendance.monthly = response.rows;
                        self.attendance.monthly_error = None;
                        if let Some(selected) = &self.attendance.monthly_selected {
                            if !self
                                .attendance
                                .monthly
                                .iter()
                                .any(|row| &row.user_id_on_device == selected)
                            {
                                self.attendance.monthly_selected = None;
                            }
                        }
                    }
                    Err(err) => self.attendance.monthly_error = Some(err),
                }
            }
            Event::Daily(result) => {
                self.attendance.daily_loading = false;
                match result {
                    Ok(response) => {
                        self.attendance.daily_total = response.total;
                        self.attendance.daily_rows = response.rows;
                        self.attendance.daily_error = None;
                    }
                    Err(err) => self.attendance.daily_error = Some(err),
                }
            }
            Event::Exported(result) => {
                self.attendance.export_busy = false;
                match result {
                    Ok(saved) => {
                        let text = format!(
                            "{}: {} ({:.1} KB)",
                            self.bundle.get("done"),
                            saved.path.display(),
                            saved.bytes as f64 / 1024.0
                        );
                        self.toast(text, false);
                    }
                    Err(err) => self.toast(err, true),
                }
            }
            Event::Employees(result) => {
                self.employees.loading = false;
                match result {
                    Ok(response) => {
                        self.employees.rows = response.employees;
                        self.employees.total = response.total;
                        self.employees.error = None;
                    }
                    Err(err) => self.employees.error = Some(err),
                }
            }
            Event::Users(result) => {
                self.admin.users_loading = false;
                match result {
                    Ok(response) => {
                        self.admin.users = response.users;
                        self.admin.users_error = None;
                    }
                    Err(err) => self.admin.users_error = Some(err),
                }
            }
            Event::UserChanged(result) => {
                self.admin.users_busy = false;
                match result {
                    Ok(()) => {
                        self.admin.new_username.clear();
                        self.admin.new_password.clear();
                        let text = self.bundle.get("done");
                        self.toast(text, false);
                        self.admin.users_loading = true;
                        self.send(Command::RefreshUsers);
                    }
                    Err(err) => self.toast(err, true),
                }
            }
            Event::ApiKeys(result) => {
                self.admin.keys_loading = false;
                match result {
                    Ok(response) => {
                        self.admin.api_keys = response.api_keys;
                        self.admin.keys_error = None;
                    }
                    Err(err) => self.admin.keys_error = Some(err),
                }
            }
            Event::ApiKeyCreated(result) => {
                self.admin.keys_busy = false;
                match result {
                    Ok(created) => {
                        self.admin.shown_key = Some(created.key);
                        self.admin.key_name.clear();
                        self.admin.keys_loading = true;
                        self.send(Command::RefreshApiKeys);
                    }
                    Err(err) => self.toast(err, true),
                }
            }
            Event::ApiKeyChanged(result) => {
                self.admin.keys_busy = false;
                match result {
                    Ok(()) => {
                        self.toast(self.t("done"), false);
                        self.admin.keys_loading = true;
                        self.send(Command::RefreshApiKeys);
                    }
                    Err(err) => self.toast(err, true),
                }
            }
            Event::Audit(result) => {
                self.admin.audit_loading = false;
                match result {
                    Ok(response) => {
                        self.admin.audit_total = response.total;
                        self.admin.audit = response.entries;
                        self.admin.audit_error = None;
                    }
                    Err(err) => self.admin.audit_error = Some(err),
                }
            }
            Event::System(result) => {
                self.admin.system_loading = false;
                match result {
                    Ok(info) => {
                        self.admin.system = Some(info);
                        self.admin.system_error = None;
                    }
                    Err(err) => self.admin.system_error = Some(err),
                }
            }
            Event::BackupDone(result) => {
                self.admin.backup_busy = false;
                match result {
                    Ok(saved) => {
                        let path = saved.path.display().to_string();
                        let text = self.tf("backupSaved", &[("path", &path)]);
                        self.toast(text, false);
                    }
                    Err(err) => self.toast(err, true),
                }
            }
            Event::RestoreDone(result) => {
                self.admin.restore_busy = false;
                match result {
                    Ok(_) => {
                        self.reset_after_logout();
                        self.screen = Screen::Login;
                        self.toast(self.t("restoreDone"), false);
                        self.send(Command::RefreshSetupStatus);
                    }
                    Err(err) => self.toast(err, true),
                }
            }
            Event::StatusHistory(result) => {
                if let Some(details) = &mut self.devices.details {
                    details.loading = false;
                    match result {
                        Ok(response) => {
                            details.total = response.total;
                            details.history = response.events;
                            details.error = None;
                        }
                        Err(err) => details.error = Some(err),
                    }
                }
            }
        }
    }
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Format a stored UTC timestamp for table display.
pub fn format_timestamp(value: &str) -> String {
    if value.is_empty() {
        return "—".to_string();
    }
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(value) {
        return parsed
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
    }
    value.to_string()
}

/// Format an optional timestamp, using a dash when absent.
pub fn format_optional(value: Option<&str>) -> String {
    value
        .map(format_timestamp)
        .unwrap_or_else(|| "—".to_string())
}
