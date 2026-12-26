//! Backend services and the worker thread that runs database/device work
//! off the UI thread.
//!
//! The desktop UI reuses the `zk-api` application layer directly (no HTTP
//! server is started): [`AuthService`] for login/RBAC/accounts, [`SetupService`]
//! for the first-run database wizard, and [`DeviceService`] for device
//! operations, reports, exports and backup/restore. Tokio is only used to
//! host the shared realtime capture pump (`subscribe_live`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use serde_json::Value;
use zk_api::application::auth::{Credentials, LoginOutcome, Principal, PrincipalKind};
use zk_api::application::dto::{
    ApiKeysResponse, AuditLogResponse, AutoLiveStatusResponse, BackfillRequest,
    CreateApiKeyResponse, DailyReportResponse, DatabaseChoiceRequest, EmployeesResponse,
    MonthlyReportResponse, OverviewResponse, ProbeRequest, RestoreResponse, SetupDatabaseResponse,
    SetupStatusResponse, StatusHistoryResponse, StoredAttendanceResponse, StoredDevicesResponse,
    SyncRequest, SystemInfoResponse, UsersResponse,
};
use zk_api::application::jobs::JobSnapshot;
use zk_api::application::live::LiveStreamEvent;
use zk_api::application::service::DeviceServiceOptions;
use zk_api::application::{AuthService, DeviceService, SetupService};
use zk_api::config::ApiConfig;
use zk_api::infrastructure::ZkCoreGateway;
use zk_api::ports::DeviceGateway;
use zk_core::model::{AttendanceRecord, Settings};
use zk_store::{Role, Store};

/// Current desktop login session (UI copy; the worker enforces RBAC).
#[derive(Debug, Clone)]
pub struct Session {
    pub principal: Principal,
    pub _token: String,
}

/// Result written to disk by an export/backup command.
#[derive(Debug, Clone)]
pub struct SavedFile {
    pub path: PathBuf,
    pub bytes: usize,
}

/// UI -> worker requests.
#[derive(Debug)]
pub enum Command {
    RefreshSetupStatus,
    TestDatabase(DatabaseChoiceRequest),
    SelectDatabase(DatabaseChoiceRequest),
    SetupAdmin {
        username: String,
        password: String,
    },
    Login {
        username: String,
        password: String,
    },
    Logout,
    RefreshOverview,
    RefreshDevices,
    StartProbe {
        ip: String,
        port: u16,
    },
    StartScan {
        range: String,
    },
    StartSync {
        ip: Option<String>,
        port: Option<u16>,
    },
    StartBackfill {
        ip: String,
        port: u16,
    },
    SetAutoLive {
        enabled: bool,
    },
    RefreshAutoLive,
    SubscribeLive {
        ip: String,
        port: u16,
    },
    StopLive,
    RefreshAttendance {
        from: Option<String>,
        to: Option<String>,
        ip: Option<String>,
        search: Option<String>,
        limit: u32,
        offset: u32,
    },
    RefreshMonthly {
        month: String,
    },
    RefreshDaily {
        from: Option<String>,
        to: Option<String>,
        ip: Option<String>,
        search: Option<String>,
        schedule_type: Option<String>,
        shift_code: Option<String>,
        override_shift: Option<String>,
        limit: u32,
        offset: u32,
    },
    ExportAttendance {
        format: String,
        path: PathBuf,
        from: Option<String>,
        to: Option<String>,
        ip: Option<String>,
        search: Option<String>,
    },
    RefreshEmployees {
        search: Option<String>,
        limit: u32,
        offset: u32,
    },
    RefreshUsers,
    CreateUser {
        username: String,
        password: String,
        role: String,
    },
    DeleteUser {
        id: i64,
    },
    RefreshApiKeys,
    CreateApiKey {
        name: String,
        role: String,
    },
    RevokeApiKey {
        id: i64,
    },
    RefreshAudit {
        limit: u32,
        offset: u32,
    },
    RefreshSystem,
    BackupDatabase {
        path: PathBuf,
    },
    RestoreDatabase {
        bytes: Vec<u8>,
    },
    StatusHistory {
        ip: String,
        port: u16,
        limit: u32,
        offset: u32,
    },
}

/// One realtime feed line shown on the Live page.
#[derive(Debug, Clone)]
pub struct LiveItem {
    pub kind: String,
    pub state: Option<String>,
    pub text: String,
}

/// Worker -> UI responses/events.
pub enum Event {
    BackendReady(Result<Arc<Backend>, String>),
    SetupStatus(Result<SetupStatusResponse, String>),
    DatabaseTested(Result<SetupDatabaseResponse, String>),
    DatabaseSelected(Result<SetupDatabaseResponse, String>),
    SetupAdminDone(Result<Session, String>),
    LoggedIn(Result<Session, String>),
    LoggedOut(Result<(), String>),
    Overview(Result<OverviewResponse, String>),
    Devices(Result<StoredDevicesResponse, String>),
    JobStarted(Result<JobSnapshot, String>),
    AutoLive(Result<AutoLiveStatusResponse, String>),
    LiveStarted { ip: String, port: u16 },
    Live(LiveItem),
    LiveClosed,
    LiveError(String),
    Attendance(Result<StoredAttendanceResponse, String>),
    Monthly(Result<MonthlyReportResponse, String>),
    Daily(Result<DailyReportResponse, String>),
    Exported(Result<SavedFile, String>),
    Employees(Result<EmployeesResponse, String>),
    Users(Result<UsersResponse, String>),
    UserChanged(Result<(), String>),
    ApiKeys(Result<ApiKeysResponse, String>),
    ApiKeyCreated(Result<CreateApiKeyResponse, String>),
    ApiKeyChanged(Result<(), String>),
    Audit(Result<AuditLogResponse, String>),
    System(Result<SystemInfoResponse, String>),
    BackupDone(Result<SavedFile, String>),
    RestoreDone(Result<RestoreResponse, String>),
    StatusHistory(Result<StatusHistoryResponse, String>),
}

/// Shared services opened once per process (or re-opened while the setup
/// wizard switches the live store between SQLite/PostgreSQL).
pub struct Backend {
    pub store: Arc<Store>,
    pub auth: Arc<AuthService>,
    pub setup: Arc<SetupService>,
    pub devices: Arc<DeviceService>,
    runtime: tokio::runtime::Runtime,
}

impl Backend {
    /// Open the configured database and wire the application services.
    pub fn open(config: ApiConfig) -> Result<Self, String> {
        let store = Arc::new(
            match &config.database.choice {
                zk_api::config::DatabaseChoice::Sqlite { path } => Store::open(path),
                zk_api::config::DatabaseChoice::Postgres { url } => Store::open_postgres(url),
            }
            .map_err(|err| err.to_string())?,
        );
        let setup = Arc::new(SetupService::new(
            Arc::clone(&store),
            config.database.clone(),
        ));
        let auth = Arc::new(AuthService::new(Arc::clone(&store), config.token.clone()));
        if let (Some(username), Some(password)) = (&config.admin_username, &config.admin_password) {
            auth.bootstrap_admin(username, password)
                .map_err(|err| err.to_string())?;
        }
        let _ = store.delete_expired_sessions(&zk_store::now_utc());

        let settings = Settings {
            password: config.device_password,
            range: config.default_range.clone(),
            ..Settings::default()
        };
        let gateway: Arc<dyn DeviceGateway> = Arc::new(ZkCoreGateway::new(settings));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("zk-bg")
            .enable_all()
            .build()
            .map_err(|err| format!("cannot start background runtime: {err}"))?;
        let devices = Arc::new(DeviceService::with_options(
            gateway,
            Arc::clone(&store),
            config.default_range.clone(),
            DeviceServiceOptions {
                sync_interval_secs: config.sync_interval_secs,
                sync_days: config.sync_days,
                webhook: config.webhook.clone(),
                user_id_width: config.user_id_width,
                auto_live: config.auto_live,
                auto_live_source: config.auto_live_source,
                config_path: Some(config.database.config_path.clone()),
            },
        ));
        {
            let _guard = runtime.enter();
            devices.start_background();
        }
        Ok(Self {
            store,
            auth,
            setup,
            devices,
            runtime,
        })
    }
}

/// Start the worker thread: it opens the backend, reports the result and
/// then processes commands one at a time. The egui context is notified on
/// every event so the UI only repaints when something actually changed.
pub fn spawn_worker(ctx: egui::Context) -> (Sender<Command>, Receiver<Event>) {
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<Command>();
    let (ev_tx, ev_rx) = std::sync::mpsc::channel::<Event>();
    std::thread::Builder::new()
        .name("zk-worker".to_string())
        .spawn(move || {
            let backend = match ApiConfig::from_env()
                .map_err(|err| err.to_string())
                .and_then(Backend::open)
            {
                Ok(backend) => Arc::new(backend),
                Err(err) => {
                    let _ = ev_tx.send(Event::BackendReady(Err(err)));
                    ctx.request_repaint();
                    return;
                }
            };
            let _ = ev_tx.send(Event::BackendReady(Ok(Arc::clone(&backend))));
            ctx.request_repaint();
            let mut worker = Worker {
                backend,
                tx: ev_tx,
                ctx,
                principal: None,
                token: None,
                live_stop: None,
                live_thread: None,
            };
            while let Ok(command) = cmd_rx.recv() {
                worker.handle(command);
            }
            worker.stop_live();
        })
        .expect("spawn worker thread");
    (cmd_tx, ev_rx)
}

struct Worker {
    backend: Arc<Backend>,
    tx: Sender<Event>,
    ctx: egui::Context,
    principal: Option<Principal>,
    token: Option<String>,
    live_stop: Option<Arc<AtomicBool>>,
    live_thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    fn send(&self, event: Event) {
        let _ = self.tx.send(event);
        self.ctx.request_repaint();
    }

    fn actor(&self) -> Result<&str, String> {
        self.principal
            .as_ref()
            .map(|principal| principal.actor.as_str())
            .ok_or_else(|| "not logged in".to_string())
    }

    fn require_admin(&self) -> Result<&Principal, String> {
        let principal = self
            .principal
            .as_ref()
            .ok_or_else(|| "not logged in".to_string())?;
        principal.require_admin().map_err(|err| err.to_string())?;
        Ok(principal)
    }

    fn stop_live(&mut self) {
        if let Some(stop) = self.live_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        // Join the previous reader so its trailing `LiveClosed` cannot
        // arrive after a new subscription has already started.
        if let Some(handle) = self.live_thread.take() {
            let _ = handle.join();
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::RefreshSetupStatus => {
                let result = self.backend.setup.status().map_err(|err| err.to_string());
                self.send(Event::SetupStatus(result));
            }
            Command::TestDatabase(request) => {
                let result = self
                    .backend
                    .setup
                    .test_database(&request)
                    .map_err(|err| err.to_string());
                self.send(Event::DatabaseTested(result));
            }
            Command::SelectDatabase(request) => {
                let result = self
                    .backend
                    .setup
                    .select_database(&request)
                    .map_err(|err| err.to_string());
                self.send(Event::DatabaseSelected(result));
            }
            Command::SetupAdmin { username, password } => {
                let result = self
                    .backend
                    .auth
                    .setup(&username, &password)
                    .map_err(|err| err.to_string())
                    .map(|outcome| self.begin_session(outcome));
                self.send(Event::SetupAdminDone(result));
            }
            Command::Login { username, password } => {
                let result = self
                    .backend
                    .auth
                    .login(&username, &password)
                    .map_err(|err| err.to_string())
                    .map(|outcome| self.begin_session(outcome));
                self.send(Event::LoggedIn(result));
            }
            Command::Logout => {
                self.stop_live();
                let mut result = Ok(());
                if let (Some(principal), Some(token)) = (self.principal.take(), self.token.take()) {
                    let credentials = Credentials {
                        bearer: Some(token),
                        ..Credentials::default()
                    };
                    if let Err(err) = self.backend.auth.logout(&principal, &credentials) {
                        result = Err(err.to_string());
                    }
                }
                self.send(Event::LoggedOut(result));
            }
            Command::RefreshOverview => {
                let result = self
                    .backend
                    .devices
                    .overview()
                    .map_err(|err| err.to_string());
                self.send(Event::Overview(result));
            }
            Command::RefreshDevices => {
                let result = self
                    .backend
                    .devices
                    .stored_devices()
                    .map_err(|err| err.to_string());
                self.send(Event::Devices(result));
            }
            Command::StartProbe { ip, port } => {
                let result = self.actor().and_then(|actor| {
                    self.require_admin()?;
                    self.backend
                        .devices
                        .start_probe_job(
                            actor,
                            ProbeRequest {
                                ip,
                                port: Some(port),
                            },
                        )
                        .map_err(|err| err.to_string())
                });
                self.send(Event::JobStarted(result));
            }
            Command::StartScan { range } => {
                let result = self.actor().and_then(|actor| {
                    self.require_admin()?;
                    self.backend
                        .devices
                        .start_scan_job(actor, Some(range), None)
                        .map_err(|err| err.to_string())
                });
                self.send(Event::JobStarted(result));
            }
            Command::StartSync { ip, port } => {
                let result = self.actor().and_then(|actor| {
                    self.require_admin()?;
                    self.backend
                        .devices
                        .start_sync_job(actor, SyncRequest { ip, port })
                        .map_err(|err| err.to_string())
                });
                self.send(Event::JobStarted(result));
            }
            Command::StartBackfill { ip, port } => {
                let result = self.actor().and_then(|actor| {
                    self.require_admin()?;
                    self.backend
                        .devices
                        .start_backfill_job(
                            actor,
                            BackfillRequest {
                                ip,
                                port: Some(port),
                            },
                        )
                        .map_err(|err| err.to_string())
                });
                self.send(Event::JobStarted(result));
            }
            Command::SetAutoLive { enabled } => {
                let result = self.actor().and_then(|actor| {
                    // Only admins may flip the background capture switch.
                    self.require_admin()?;
                    self.backend
                        .devices
                        .set_auto_live(actor, enabled)
                        .map_err(|err| err.to_string())
                });
                self.send(Event::AutoLive(result));
            }
            Command::RefreshAutoLive => {
                self.send(Event::AutoLive(Ok(self.backend.devices.auto_live_status())));
            }
            Command::SubscribeLive { ip, port } => {
                self.stop_live();
                let actor = self.actor().unwrap_or("anonymous").to_string();
                let result = {
                    let _guard = self.backend.runtime.enter();
                    self.backend
                        .devices
                        .subscribe_live(&actor, Some(&ip), Some(&port.to_string()))
                };
                match result {
                    Ok(mut receiver) => {
                        let stop = Arc::new(AtomicBool::new(false));
                        self.live_stop = Some(Arc::clone(&stop));
                        self.send(Event::LiveStarted { ip, port });
                        let tx = self.tx.clone();
                        let ctx = self.ctx.clone();
                        let handle = std::thread::Builder::new()
                            .name("zk-live-ui".to_string())
                            .spawn(move || {
                                loop {
                                    if stop.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    match receiver.try_recv() {
                                        Ok(event) => {
                                            let _ = tx.send(Event::Live(live_item(&event)));
                                            ctx.request_repaint();
                                        }
                                        Err(tokio::sync::broadcast::error::TryRecvError::Empty) => {
                                            std::thread::sleep(Duration::from_millis(100));
                                        }
                                        Err(
                                            tokio::sync::broadcast::error::TryRecvError::Lagged(_),
                                        ) => {}
                                        Err(
                                            tokio::sync::broadcast::error::TryRecvError::Closed,
                                        ) => {
                                            break;
                                        }
                                    }
                                }
                                let _ = tx.send(Event::LiveClosed);
                                ctx.request_repaint();
                            })
                            .expect("spawn live UI thread");
                        self.live_thread = Some(handle);
                    }
                    Err(err) => self.send(Event::LiveError(err.to_string())),
                }
            }
            Command::StopLive => {
                self.stop_live();
            }
            Command::RefreshAttendance {
                from,
                to,
                ip,
                search,
                limit,
                offset,
            } => {
                let result = self
                    .backend
                    .devices
                    .stored_attendance(
                        from.as_deref(),
                        to.as_deref(),
                        ip.as_deref(),
                        None,
                        search.as_deref(),
                        Some(&limit.to_string()),
                        Some(&offset.to_string()),
                        false,
                    )
                    .map_err(|err| err.to_string());
                self.send(Event::Attendance(result));
            }
            Command::RefreshMonthly { month } => {
                let result = self
                    .backend
                    .devices
                    .monthly_report(Some(&month), None, None)
                    .map_err(|err| err.to_string());
                self.send(Event::Monthly(result));
            }
            Command::RefreshDaily {
                from,
                to,
                ip,
                search,
                schedule_type,
                shift_code,
                override_shift,
                limit,
                offset,
            } => {
                let result = self
                    .backend
                    .devices
                    .daily_report(
                        from.as_deref(),
                        to.as_deref(),
                        ip.as_deref(),
                        None,
                        search.as_deref(),
                        schedule_type.as_deref(),
                        shift_code.as_deref(),
                        override_shift.as_deref(),
                        Some(&limit.to_string()),
                        Some(&offset.to_string()),
                    )
                    .map_err(|err| err.to_string());
                self.send(Event::Daily(result));
            }
            Command::ExportAttendance {
                format,
                path,
                from,
                to,
                ip,
                search,
            } => {
                let result = self.actor().and_then(|actor| {
                    let bytes = self
                        .backend
                        .devices
                        .export_attendance(
                            actor,
                            &format,
                            from.as_deref(),
                            to.as_deref(),
                            ip.as_deref(),
                            None,
                            search.as_deref(),
                        )
                        .map_err(|err| err.to_string())?;
                    let len = bytes.len();
                    std::fs::write(&path, bytes).map_err(|err| err.to_string())?;
                    Ok(SavedFile { path, bytes: len })
                });
                self.send(Event::Exported(result));
            }
            Command::RefreshEmployees {
                search,
                limit,
                offset,
            } => {
                let result = self
                    .backend
                    .devices
                    .stored_employees(
                        search.as_deref(),
                        Some(&limit.to_string()),
                        Some(&offset.to_string()),
                    )
                    .map_err(|err| err.to_string());
                self.send(Event::Employees(result));
            }
            Command::RefreshUsers => {
                let result = self.require_admin().and_then(|_| {
                    self.backend
                        .auth
                        .list_users()
                        .map_err(|err| err.to_string())
                });
                self.send(Event::Users(result));
            }
            Command::CreateUser {
                username,
                password,
                role,
            } => {
                let result = self.require_admin().and_then(|principal| {
                    self.backend
                        .auth
                        .create_user(&principal.actor, &username, &password, Some(&role))
                        .map(|_| ())
                        .map_err(|err| err.to_string())
                });
                self.send(Event::UserChanged(result));
            }
            Command::DeleteUser { id } => {
                let result = self.require_admin().and_then(|principal| {
                    self.backend
                        .auth
                        .delete_user(principal, id)
                        .map_err(|err| err.to_string())
                });
                self.send(Event::UserChanged(result));
            }
            Command::RefreshApiKeys => {
                let result = self.require_admin().and_then(|_| {
                    self.backend
                        .auth
                        .list_api_keys()
                        .map_err(|err| err.to_string())
                });
                self.send(Event::ApiKeys(result));
            }
            Command::CreateApiKey { name, role } => {
                let result = self.require_admin().and_then(|principal| {
                    self.backend
                        .auth
                        .create_api_key(&principal.actor, &name, Some(&role))
                        .map_err(|err| err.to_string())
                });
                self.send(Event::ApiKeyCreated(result));
            }
            Command::RevokeApiKey { id } => {
                let result = self.require_admin().and_then(|principal| {
                    self.backend
                        .auth
                        .revoke_api_key(&principal.actor, id)
                        .map_err(|err| err.to_string())
                });
                self.send(Event::ApiKeyChanged(result));
            }
            Command::RefreshAudit { limit, offset } => {
                let result = self.require_admin().and_then(|_| {
                    self.backend
                        .auth
                        .audit_log(limit, offset)
                        .map_err(|err| err.to_string())
                });
                self.send(Event::Audit(result));
            }
            Command::RefreshSystem => {
                let result = self.require_admin().and_then(|_| {
                    self.backend
                        .setup
                        .system_info()
                        .map_err(|err| err.to_string())
                });
                self.send(Event::System(result));
            }
            Command::BackupDatabase { path } => {
                let result = self.actor().and_then(|actor| {
                    self.require_admin()?;
                    let bytes = self
                        .backend
                        .devices
                        .backup_database(actor)
                        .map_err(|err| err.to_string())?;
                    let len = bytes.len();
                    std::fs::write(&path, bytes).map_err(|err| err.to_string())?;
                    Ok(SavedFile { path, bytes: len })
                });
                self.send(Event::BackupDone(result));
            }
            Command::RestoreDatabase { bytes } => {
                let result = self.actor().and_then(|actor| {
                    self.require_admin()?;
                    self.backend
                        .devices
                        .restore_database(actor, &bytes)
                        .map_err(|err| err.to_string())
                });
                if result.is_ok() {
                    // The restored database may not contain this account.
                    self.stop_live();
                    self.principal = None;
                    self.token = None;
                }
                self.send(Event::RestoreDone(result));
            }
            Command::StatusHistory {
                ip,
                port,
                limit,
                offset,
            } => {
                let result = self
                    .backend
                    .devices
                    .status_history(
                        &ip,
                        Some(&port.to_string()),
                        Some(&limit.to_string()),
                        Some(&offset.to_string()),
                    )
                    .map_err(|err| err.to_string());
                self.send(Event::StatusHistory(result));
            }
        }
    }

    fn begin_session(&mut self, outcome: LoginOutcome) -> Session {
        let token = outcome.token;
        let user = outcome.user;
        let principal = Principal {
            actor: user.username.clone(),
            role: user.role,
            kind: PrincipalKind::Session { user_id: user.id },
            user: Some(user),
        };
        self.principal = Some(principal.clone());
        self.token = Some(token.clone());
        Session {
            principal,
            _token: token,
        }
    }
}

/// Convert one SSE-shaped live event into a compact display item.
fn live_item(event: &LiveStreamEvent) -> LiveItem {
    match event.event {
        "punch" => {
            let record: Option<AttendanceRecord> =
                serde_json::from_value(event.data.get("record").cloned().unwrap_or(Value::Null))
                    .ok();
            let text = match record {
                Some(record) => {
                    let who = if record.user_name.trim().is_empty() {
                        record.user_id.clone()
                    } else {
                        format!("{} ({})", record.user_name, record.user_id)
                    };
                    format!(
                        "{} • {} • {}",
                        who,
                        record.timestamp,
                        event.data["device"]["ip"].as_str().unwrap_or("-")
                    )
                }
                None => event.data.to_string(),
            };
            LiveItem {
                kind: "punch".to_string(),
                state: None,
                text,
            }
        }
        "state" => LiveItem {
            kind: "state".to_string(),
            state: event.data["state"].as_str().map(str::to_string),
            text: event.data["detail"].as_str().unwrap_or("").to_string(),
        },
        "error" => LiveItem {
            kind: "error".to_string(),
            state: None,
            text: event.data["error"].as_str().unwrap_or("").to_string(),
        },
        other => LiveItem {
            kind: other.to_string(),
            state: None,
            text: event.data.to_string(),
        },
    }
}

/// Role helper for the UI (viewer cannot see the Admin page).
pub fn is_admin(session: &Session) -> bool {
    session.principal.role == Role::Admin
}
