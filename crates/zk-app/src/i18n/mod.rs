//! Multi-language support: each language is a complete `Strings` bundle
//! (the compiler checks for missing keys).
//!
//! Convention: templates use `{}` for parameters, filled by [`fmt`].

use zk_core::{Language, LiveState, LogKind, RecordSource};

pub mod en;
pub mod vi;
pub mod zh_cn;
pub mod zh_tw;

/// All UI strings of one language.
pub struct Strings {
    // --- branding / general ---
    pub app_name: &'static str,
    pub settings_title: &'static str,
    // --- toolbar ---
    pub label_range: &'static str,
    pub range_hint: &'static str,
    pub btn_local_range: &'static str,
    pub label_port: &'static str,
    pub label_password: &'static str,
    pub label_timeout: &'static str,
    pub label_threads: &'static str,
    pub btn_scan: &'static str,
    pub btn_stop_scan: &'static str,
    pub btn_probe_all: &'static str,
    pub btn_fetch_all: &'static str,
    pub btn_trace_all: &'static str,
    pub btn_stop_all_trace: &'static str,
    pub btn_save: &'static str,
    pub btn_clear_records: &'static str,
    pub chk_verify: &'static str,
    pub chk_verify_hint: &'static str,
    pub chk_try_udp: &'static str,
    pub chk_try_udp_hint: &'static str,
    pub chk_preload: &'static str,
    pub chk_preload_hint: &'static str,
    pub chk_reconnect: &'static str,
    pub label_ui_scale: &'static str,
    pub ui_scale_hint: &'static str,
    // --- tabs ---
    pub tab_devices: &'static str,
    pub tab_attendance: &'static str,
    pub tab_live: &'static str,
    pub tab_logs: &'static str,
    pub tab_settings: &'static str,
    // --- device panel ---
    pub devices_header: &'static str,
    pub btn_clear_devices: &'static str,
    pub side_local_ip: &'static str,
    pub side_data_dir: &'static str,
    pub no_devices: &'static str,
    pub no_devices_hint: &'static str,
    pub btn_info: &'static str,
    pub btn_fetch: &'static str,
    pub btn_trace: &'static str,
    pub btn_stop_trace: &'static str,
    pub btn_filter: &'static str,
    pub proto_tcp: &'static str,
    pub proto_udp: &'static str,
    pub card_meta: &'static str,
    pub card_counts: &'static str,
    pub card_seen: &'static str,
    // --- devices tab ---
    pub detail_title: &'static str,
    pub field_ip: &'static str,
    pub field_protocol: &'static str,
    pub field_name: &'static str,
    pub field_serial: &'static str,
    pub field_firmware: &'static str,
    pub field_platform: &'static str,
    pub field_mac: &'static str,
    pub field_device_time: &'static str,
    pub field_users: &'static str,
    pub field_records: &'static str,
    pub field_fingers: &'static str,
    pub field_faces: &'static str,
    pub field_known: &'static str,
    pub field_first_seen: &'static str,
    pub field_last_seen: &'static str,
    pub col_ip: &'static str,
    pub col_name: &'static str,
    pub col_serial: &'static str,
    pub col_firmware: &'static str,
    pub col_users: &'static str,
    pub col_records: &'static str,
    pub col_updated: &'static str,
    pub col_actions: &'static str,
    pub devices_empty: &'static str,
    // --- attendance log tab ---
    pub label_search: &'static str,
    pub search_hint: &'static str,
    pub label_device: &'static str,
    pub option_all: &'static str,
    pub label_from: &'static str,
    pub label_to: &'static str,
    pub date_hint: &'static str,
    pub label_source: &'static str,
    pub btn_export_csv: &'static str,
    pub btn_reset_filters: &'static str,
    pub records_count: &'static str,
    pub verify_hint: &'static str,
    pub attendance_empty: &'static str,
    pub col_device: &'static str,
    pub col_user_id: &'static str,
    pub col_user_name: &'static str,
    pub col_time: &'static str,
    pub col_punch: &'static str,
    pub col_verify: &'static str,
    pub col_source: &'static str,
    // --- data labels ---
    pub punch_0: &'static str,
    pub punch_1: &'static str,
    pub punch_2: &'static str,
    pub punch_3: &'static str,
    pub punch_4: &'static str,
    pub punch_5: &'static str,
    pub punch_other: &'static str,
    pub source_history: &'static str,
    pub source_live: &'static str,
    // --- realtime trace tab ---
    pub live_none: &'static str,
    pub live_hint: &'static str,
    pub live_feed_title: &'static str,
    pub btn_clear_feed: &'static str,
    pub live_waiting: &'static str,
    pub btn_stop: &'static str,
    pub btn_restart: &'static str,
    pub live_meta: &'static str,
    pub state_connecting: &'static str,
    pub state_active: &'static str,
    pub state_reconnecting: &'static str,
    pub state_stopped: &'static str,
    // --- log tab ---
    pub label_level: &'static str,
    pub label_search_logs: &'static str,
    pub search_logs_hint: &'static str,
    pub auto_scroll: &'static str,
    pub btn_export_logs: &'static str,
    pub btn_clear_logs: &'static str,
    pub log_count: &'static str,
    // --- settings tab ---
    pub sec_ui: &'static str,
    pub sec_network: &'static str,
    pub sec_storage: &'static str,
    pub sec_about: &'static str,
    pub label_language: &'static str,
    pub label_theme: &'static str,
    pub theme_dark: &'static str,
    pub theme_light: &'static str,
    pub theme_system: &'static str,
    pub data_dir: &'static str,
    pub btn_open_dir: &'static str,
    pub btn_reset_cache: &'static str,
    pub reset_cache_confirm: &'static str,
    pub btn_cancel: &'static str,
    pub btn_confirm: &'static str,
    pub limits_note: &'static str,
    pub about_note: &'static str,
    pub version: &'static str,
    pub btn_save_settings: &'static str,
    // --- file dialogs ---
    pub save_csv_title: &'static str,
    pub save_log_title: &'static str,
    pub filter_csv: &'static str,
    pub filter_log: &'static str,
    // --- status bar ---
    pub status_counts: &'static str,
    pub saving: &'static str,
    // --- log message templates ---
    pub log_app_started: &'static str,
    pub log_local_ip: &'static str,
    pub log_cache_loaded: &'static str,
    pub log_data_saved: &'static str,
    pub log_save_failed: &'static str,
    pub log_records_cleared: &'static str,
    pub log_logs_cleared: &'static str,
    pub log_devices_cleared: &'static str,
    pub log_records_trimmed: &'static str,
    pub log_range_invalid: &'static str,
    pub log_scan_start: &'static str,
    pub log_scan_done: &'static str,
    pub log_scan_stopped: &'static str,
    pub log_port_open: &'static str,
    pub log_not_zk: &'static str,
    pub log_udp_noreply: &'static str,
    pub log_device_found: &'static str,
    pub log_connect_start: &'static str,
    pub log_connect_ok: &'static str,
    pub log_connect_fail: &'static str,
    pub log_info_read: &'static str,
    pub log_users_read: &'static str,
    pub log_users_fail: &'static str,
    pub log_history_start: &'static str,
    pub log_history_done: &'static str,
    pub log_history_truncated: &'static str,
    pub log_preload_start: &'static str,
    pub log_preload_done: &'static str,
    pub log_preload_fail: &'static str,
    pub log_trace_start: &'static str,
    pub log_trace_active: &'static str,
    pub log_trace_punch: &'static str,
    pub log_trace_error: &'static str,
    pub log_trace_reconnect: &'static str,
    pub log_trace_stopped: &'static str,
    pub log_request_info: &'static str,
    pub log_request_history: &'static str,
    pub log_export_csv: &'static str,
    pub log_export_csv_fail: &'static str,
    pub log_export_logs: &'static str,
    pub log_export_logs_fail: &'static str,
    pub log_task_failed: &'static str,
}

/// Get the string bundle of a language.
pub fn strings(language: Language) -> &'static Strings {
    match language {
        Language::Vi => &vi::STRINGS,
        Language::En => &en::STRINGS,
        Language::ZhCn => &zh_cn::STRINGS,
        Language::ZhTw => &zh_tw::STRINGS,
    }
}

/// Fill a parameter into a template (replace only the first `{}`).
pub fn fmt(template: &str, detail: &str) -> String {
    template.replacen("{}", detail, 1)
}

/// Fill several parameters into a template in the order of the `{}` markers.
pub fn fmt_all(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 24);
    let mut rest = template;
    for arg in args {
        match rest.split_once("{}") {
            Some((head, tail)) => {
                out.push_str(head);
                out.push_str(arg);
                rest = tail;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Language name shown in the picker (always in its native form).
pub fn language_name(language: Language) -> &'static str {
    match language {
        Language::Vi => "Tiếng Việt",
        Language::En => "English",
        Language::ZhCn => "简体中文",
        Language::ZhTw => "繁體中文",
    }
}

/// Vietnamese/English/Chinese label for the `punch` code.
pub fn punch_label(language: Language, punch: u8) -> String {
    let s = strings(language);
    match punch {
        0 => s.punch_0.to_string(),
        1 => s.punch_1.to_string(),
        2 => s.punch_2.to_string(),
        3 => s.punch_3.to_string(),
        4 => s.punch_4.to_string(),
        5 => s.punch_5.to_string(),
        other => fmt(s.punch_other, &other.to_string()),
    }
}

/// Data source label.
pub fn source_label(language: Language, source: RecordSource) -> &'static str {
    let s = strings(language);
    match source {
        RecordSource::History => s.source_history,
        RecordSource::Live => s.source_live,
    }
}

/// Trace session state label.
pub fn live_state_label(language: Language, state: LiveState) -> &'static str {
    let s = strings(language);
    match state {
        LiveState::Connecting => s.state_connecting,
        LiveState::Active => s.state_active,
        LiveState::Reconnecting => s.state_reconnecting,
        LiveState::Stopped => s.state_stopped,
    }
}

/// Translate one log line (template per `LogKind`) into the selected language.
pub fn log_text(language: Language, kind: LogKind, detail: &str) -> String {
    let s = strings(language);
    let template = match kind {
        LogKind::AppStarted => s.log_app_started,
        LogKind::LocalIp => s.log_local_ip,
        LogKind::CacheLoaded => s.log_cache_loaded,
        LogKind::DataSaved => s.log_data_saved,
        LogKind::DataSaveFailed => s.log_save_failed,
        LogKind::RecordsCleared => s.log_records_cleared,
        LogKind::LogsCleared => s.log_logs_cleared,
        LogKind::DevicesCleared => s.log_devices_cleared,
        LogKind::RecordsTrimmed => s.log_records_trimmed,
        LogKind::RangeInvalid => s.log_range_invalid,
        LogKind::ScanStart => s.log_scan_start,
        LogKind::ScanDone => s.log_scan_done,
        LogKind::ScanStopped => s.log_scan_stopped,
        LogKind::PortOpen => s.log_port_open,
        LogKind::HostNotZk => s.log_not_zk,
        LogKind::UdpNoReply => s.log_udp_noreply,
        LogKind::DeviceFound => s.log_device_found,
        LogKind::ConnectStart => s.log_connect_start,
        LogKind::ConnectOk => s.log_connect_ok,
        LogKind::ConnectFail => s.log_connect_fail,
        LogKind::InfoRead => s.log_info_read,
        LogKind::UsersRead => s.log_users_read,
        LogKind::UsersFail => s.log_users_fail,
        LogKind::HistoryStart => s.log_history_start,
        LogKind::HistoryDone => s.log_history_done,
        LogKind::HistoryTruncated => s.log_history_truncated,
        LogKind::PreloadStart => s.log_preload_start,
        LogKind::PreloadDone => s.log_preload_done,
        LogKind::PreloadFail => s.log_preload_fail,
        LogKind::TraceStart => s.log_trace_start,
        LogKind::TraceActive => s.log_trace_active,
        LogKind::TracePunch => s.log_trace_punch,
        LogKind::TraceError => s.log_trace_error,
        LogKind::TraceReconnect => s.log_trace_reconnect,
        LogKind::TraceStopped => s.log_trace_stopped,
        LogKind::RequestInfo => s.log_request_info,
        LogKind::RequestHistory => s.log_request_history,
        LogKind::ExportCsvDone => s.log_export_csv,
        LogKind::ExportCsvFail => s.log_export_csv_fail,
        LogKind::ExportLogsDone => s.log_export_logs,
        LogKind::ExportLogsFail => s.log_export_logs_fail,
        LogKind::TaskFailed => s.log_task_failed,
    };
    fmt(template, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Log message templates WITH a parameter (`{}`).
    fn log_templates_with_arg(s: &'static Strings) -> Vec<(&'static str, &'static str)> {
        vec![
            ("log_app_started", s.log_app_started),
            ("log_local_ip", s.log_local_ip),
            ("log_cache_loaded", s.log_cache_loaded),
            ("log_data_saved", s.log_data_saved),
            ("log_save_failed", s.log_save_failed),
            ("log_records_trimmed", s.log_records_trimmed),
            ("log_range_invalid", s.log_range_invalid),
            ("log_scan_start", s.log_scan_start),
            ("log_scan_done", s.log_scan_done),
            ("log_scan_stopped", s.log_scan_stopped),
            ("log_port_open", s.log_port_open),
            ("log_not_zk", s.log_not_zk),
            ("log_udp_noreply", s.log_udp_noreply),
            ("log_device_found", s.log_device_found),
            ("log_connect_start", s.log_connect_start),
            ("log_connect_ok", s.log_connect_ok),
            ("log_connect_fail", s.log_connect_fail),
            ("log_info_read", s.log_info_read),
            ("log_users_read", s.log_users_read),
            ("log_users_fail", s.log_users_fail),
            ("log_history_start", s.log_history_start),
            ("log_history_done", s.log_history_done),
            ("log_history_truncated", s.log_history_truncated),
            ("log_preload_start", s.log_preload_start),
            ("log_preload_done", s.log_preload_done),
            ("log_preload_fail", s.log_preload_fail),
            ("log_trace_start", s.log_trace_start),
            ("log_trace_punch", s.log_trace_punch),
            ("log_trace_error", s.log_trace_error),
            ("log_trace_reconnect", s.log_trace_reconnect),
            ("log_trace_stopped", s.log_trace_stopped),
            ("log_request_info", s.log_request_info),
            ("log_request_history", s.log_request_history),
            ("log_export_csv", s.log_export_csv),
            ("log_export_csv_fail", s.log_export_csv_fail),
            ("log_export_logs", s.log_export_logs),
            ("log_export_logs_fail", s.log_export_logs_fail),
            ("log_task_failed", s.log_task_failed),
        ]
    }

    /// Log message templates WITHOUT a parameter.
    fn log_templates_without_arg(s: &'static Strings) -> Vec<(&'static str, &'static str)> {
        vec![
            ("log_records_cleared", s.log_records_cleared),
            ("log_logs_cleared", s.log_logs_cleared),
            ("log_devices_cleared", s.log_devices_cleared),
            ("log_trace_active", s.log_trace_active),
        ]
    }

    #[test]
    fn every_log_template_has_placeholder() {
        for language in Language::ALL {
            for (name, template) in log_templates_with_arg(strings(language)) {
                assert_eq!(
                    template.matches("{}").count(),
                    1,
                    "{language:?}.{name} must have exactly one placeholder: {template:?}"
                );
            }
            for (name, template) in log_templates_without_arg(strings(language)) {
                assert_eq!(
                    template.matches("{}").count(),
                    0,
                    "{language:?}.{name} must not have a placeholder: {template:?}"
                );
            }
        }
    }

    #[test]
    fn value_templates_have_expected_placeholders() {
        for language in Language::ALL {
            let s = strings(language);
            let cases = [
                ("devices_header", s.devices_header, 1usize),
                ("side_local_ip", s.side_local_ip, 1),
                ("side_data_dir", s.side_data_dir, 1),
                ("data_dir", s.data_dir, 1),
                ("card_meta", s.card_meta, 4),
                ("card_counts", s.card_counts, 3),
                ("card_seen", s.card_seen, 1),
                ("detail_title", s.detail_title, 1),
                ("records_count", s.records_count, 2),
                ("live_feed_title", s.live_feed_title, 1),
                ("live_meta", s.live_meta, 2),
                ("log_count", s.log_count, 1),
                ("status_counts", s.status_counts, 3),
                ("saving", s.saving, 1),
                ("version", s.version, 1),
            ];
            for (name, template, expected) in cases {
                assert_eq!(
                    template.matches("{}").count(),
                    expected,
                    "{language:?}.{name} needs {expected} placeholders: {template:?}"
                );
            }
        }
    }

    #[test]
    fn fmt_and_fmt_all_fill_in_order() {
        assert_eq!(fmt("a {} b", "1"), "a 1 b");
        assert_eq!(fmt_all("a {} b {} c", &["1", "2"]), "a 1 b 2 c");
        assert_eq!(fmt_all("a {} b {}", &["1"]), "a 1 b {}");
    }

    #[test]
    fn log_lines_are_retranslated_per_language() {
        let vi = log_text(Language::Vi, LogKind::AppStarted, "0.2.0");
        let en = log_text(Language::En, LogKind::AppStarted, "0.2.0");
        let cn = log_text(Language::ZhCn, LogKind::AppStarted, "0.2.0");
        assert!(vi.contains("0.2.0") && en.contains("0.2.0") && cn.contains("0.2.0"));
        assert_ne!(vi, en);
        assert_ne!(en, cn);
    }

    #[test]
    fn four_languages_are_distinct() {
        let vi = strings(Language::Vi);
        let en = strings(Language::En);
        let cn = strings(Language::ZhCn);
        let tw = strings(Language::ZhTw);
        assert_ne!(vi.btn_scan, en.btn_scan);
        assert_ne!(en.tab_devices, cn.tab_devices);
        assert_ne!(cn.tab_devices, tw.tab_devices);
        assert_eq!(language_name(Language::ZhTw), "繁體中文");
    }
}
