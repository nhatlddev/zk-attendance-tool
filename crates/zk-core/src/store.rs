//! Local data storage (JSON) and report export to files.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};
use crate::model::{AttendanceRecord, DeviceInfo, LogEntry, Settings};

/// Limit on attendance records kept in memory / on disk.
pub const MAX_STORED_RECORDS: usize = 800_000;
/// When the limit is exceeded, trim in large chunks (avoid O(n²)).
pub const TRIM_CHUNK: usize = 50_000;
/// Limit on the number of log lines kept.
pub const MAX_STORED_LOGS: usize = 5_000;

/// Whole state persisted between runs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Persisted {
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub devices: Vec<DeviceInfo>,
    #[serde(default)]
    pub records: Vec<AttendanceRecord>,
    #[serde(default)]
    pub user_names: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub logs: Vec<LogEntry>,
}

/// Data directory: prefer `data` next to the executable, then `%APPDATA%`.
pub fn data_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("data"));
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        candidates.push(PathBuf::from(appdata).join("zk-attendance-tool"));
    }
    candidates.push(PathBuf::from("data"));

    for candidate in &candidates {
        if fs::create_dir_all(candidate).is_ok() {
            return candidate.clone();
        }
    }
    PathBuf::from("data")
}

/// Path of the state file inside the data directory.
pub fn state_path(dir: &Path) -> PathBuf {
    dir.join("state.json")
}

/// Read the saved data (if present and valid).
pub fn load(dir: &Path) -> Option<Persisted> {
    let path = state_path(dir);
    let text = fs::read_to_string(&path).ok()?;
    match serde_json::from_str::<Persisted>(&text) {
        Ok(data) => Some(data),
        Err(err) => {
            eprintln!("[store] cannot read {path:?}: {err}");
            None
        }
    }
}

/// Write the data to disk (temporary file then rename to avoid data corruption).
pub fn save(dir: &Path, data: &Persisted) -> Result<()> {
    fs::create_dir_all(dir).map_err(|err| CoreError::Io(format!("{dir:?}: {err}")))?;
    let path = state_path(dir);
    let tmp = dir.join("state.json.tmp");
    let json = serde_json::to_string(data)?;
    fs::write(&tmp, json).map_err(|err| CoreError::Io(format!("{tmp:?}: {err}")))?;
    fs::rename(&tmp, &path).map_err(|err| CoreError::Io(format!("{path:?}: {err}")))?;
    Ok(())
}

/// One CSV row already translated by the UI layer (so core stays language independent).
pub struct CsvRow<'a> {
    pub device: &'a str,
    pub user_id: &'a str,
    pub user_name: &'a str,
    pub timestamp: &'a str,
    pub punch: &'a str,
    pub verify: &'a str,
    pub source: &'a str,
    pub fetched_at: &'a str,
}

/// Export attendance records to CSV (with a UTF-8 BOM so Excel displays them correctly).
pub fn export_records_csv(path: &Path, header: &[&str], rows: &[CsvRow<'_>]) -> Result<()> {
    let file = fs::File::create(path).map_err(|err| CoreError::Io(format!("{path:?}: {err}")))?;
    let mut writer = std::io::BufWriter::new(file);
    writer
        .write_all(b"\xEF\xBB\xBF")
        .map_err(|err| CoreError::Io(err.to_string()))?;
    let mut csv_writer = csv::WriterBuilder::new().from_writer(writer);
    csv_writer
        .write_record(header)
        .map_err(|err| CoreError::Io(err.to_string()))?;
    for row in rows {
        csv_writer
            .write_record([
                row.device,
                row.user_id,
                row.user_name,
                row.timestamp,
                row.punch,
                row.verify,
                row.source,
                row.fetched_at,
            ])
            .map_err(|err| CoreError::Io(err.to_string()))?;
    }
    csv_writer
        .flush()
        .map_err(|err| CoreError::Io(err.to_string()))?;
    Ok(())
}

/// Export the translated log to a text file (each element is one line).
pub fn export_log_lines(path: &Path, lines: &[String]) -> Result<()> {
    let mut bytes = Vec::with_capacity(1024 + lines.len() * 64);
    bytes.extend_from_slice(b"\xEF\xBB\xBF");
    for line in lines {
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    }
    fs::write(path, bytes).map_err(|err| CoreError::Io(format!("{path:?}: {err}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LogKind, LogLevel, RecordSource};

    fn sample_record() -> AttendanceRecord {
        AttendanceRecord {
            device: "192.168.1.201".to_string(),
            user_id: "1001".to_string(),
            user_name: "Nguyen Van A".to_string(),
            timestamp: "2024-05-02 08:01:03".to_string(),
            status: 1,
            punch: 0,
            source: RecordSource::History,
            fetched_at: "2024-05-02 09:00:00".to_string(),
        }
    }

    #[test]
    fn saves_and_loads_state() {
        let dir = std::env::temp_dir().join(format!("zk-core-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let mut data = Persisted::default();
        data.settings.range = "10.0.0.0/24".to_string();
        data.settings.language = crate::model::Language::En;
        data.records.push(sample_record());
        data.devices.push(DeviceInfo {
            ip: "192.168.1.201".to_string(),
            port: 4370,
            ..Default::default()
        });
        data.logs.push(LogEntry::new(
            LogLevel::Info,
            "app",
            LogKind::CacheLoaded,
            "1 / 1",
        ));

        save(&dir, &data).expect("save");
        let loaded = load(&dir).expect("load");
        assert_eq!(loaded.settings.range, "10.0.0.0/24");
        assert_eq!(loaded.settings.language, crate::model::Language::En);
        assert_eq!(loaded.records.len(), 1);
        assert_eq!(loaded.devices.len(), 1);
        assert_eq!(loaded.logs.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exports_csv_with_bom_and_header() {
        let path = std::env::temp_dir().join(format!("zk-core-export-{}.csv", std::process::id()));
        let record = sample_record();
        let punch = "In";
        let verify = "1";
        let source = "History";
        let rows = [CsvRow {
            device: &record.device,
            user_id: &record.user_id,
            user_name: &record.user_name,
            timestamp: &record.timestamp,
            punch,
            verify,
            source,
            fetched_at: &record.fetched_at,
        }];
        let header = [
            "Device", "Code", "Name", "Time", "Punch", "Verify", "Source", "Fetched",
        ];
        export_records_csv(&path, &header, &rows).expect("export");

        let bytes = fs::read(&path).expect("read");
        assert!(bytes.starts_with(b"\xEF\xBB\xBF"), "must start with BOM");
        let text = String::from_utf8_lossy(&bytes[3..]).to_string();
        assert!(text.contains("Device"));
        assert!(text.contains("Nguyen Van A"));
        assert!(text.contains("In"));
        let _ = fs::remove_file(&path);
    }
}
