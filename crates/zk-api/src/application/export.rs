//! Attendance export builders: CSV (UTF-8 BOM so Excel renders
//! Vietnamese names correctly) and real `.xlsx` workbooks via
//! `rust_xlsxwriter` (pure Rust, no system libraries, Windows-safe).
//!
//! Pure functions over already-queried rows; the service layer owns
//! filtering, the row cap and the audit entry.

use rust_xlsxwriter::{Format, Workbook};
use zk_store::StoredAttendance;

use crate::error::ApiError;

/// Column headers shared by both export formats (English, stable for
/// downstream HR/payroll imports).
pub const EXPORT_HEADERS: [&str; 8] = [
    "timestamp",
    "device_ip",
    "device_port",
    "user_id",
    "user_name",
    "status",
    "punch",
    "source",
];

fn row_values(record: &StoredAttendance) -> [String; 8] {
    [
        record.timestamp.clone(),
        record.device_ip.clone(),
        record.device_port.to_string(),
        record.user_id_on_device.clone(),
        record.user_name.clone().unwrap_or_default(),
        record.status.to_string(),
        record.punch.to_string(),
        record.source.clone(),
    ]
}

/// CSV bytes with a UTF-8 BOM and CRLF line endings (Excel-friendly).
pub fn attendance_csv(records: &[StoredAttendance]) -> Vec<u8> {
    let mut out = Vec::with_capacity(records.len() * 64 + 128);
    out.extend_from_slice(b"\xEF\xBB\xBF");
    out.extend_from_slice(EXPORT_HEADERS.join(",").as_bytes());
    out.extend_from_slice(b"\r\n");
    for record in records {
        let cells: Vec<String> = row_values(record).iter().map(|v| csv_escape(v)).collect();
        out.extend_from_slice(cells.join(",").as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// `.xlsx` workbook bytes: bold shaded header, frozen top row,
/// autofilter and sensible column widths. Port/status/punch are
/// written as numbers so Excel can sort/filter them numerically.
pub fn attendance_xlsx(records: &[StoredAttendance]) -> Result<Vec<u8>, ApiError> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet
        .set_name("Attendance")
        .map_err(|err| ApiError::internal(format!("xlsx export failed: {err}")))?;

    let header_format = Format::new()
        .set_bold()
        .set_background_color("D9E2F3")
        .set_border(rust_xlsxwriter::FormatBorder::Thin);
    let widths = [20.0, 15.0, 12.0, 12.0, 24.0, 10.0, 10.0, 12.0];
    for (col, (header, width)) in EXPORT_HEADERS.iter().zip(widths).enumerate() {
        let col = col as u16;
        sheet
            .write_string_with_format(0, col, *header, &header_format)
            .map_err(|err| ApiError::internal(format!("xlsx export failed: {err}")))?;
        sheet
            .set_column_width(col, width)
            .map_err(|err| ApiError::internal(format!("xlsx export failed: {err}")))?;
    }
    for (index, record) in records.iter().enumerate() {
        let row = (index + 1) as u32;
        let values = row_values(record);
        for (col, value) in values.iter().enumerate() {
            let col = col as u16;
            // Numeric columns: device_port, status, punch.
            let result = if matches!(col, 2 | 5 | 6) {
                sheet.write_number(row, col, value.parse::<f64>().unwrap_or_default())
            } else {
                sheet.write_string(row, col, value)
            };
            result.map_err(|err| ApiError::internal(format!("xlsx export failed: {err}")))?;
        }
    }
    sheet
        .set_freeze_panes(1, 0)
        .map_err(|err| ApiError::internal(format!("xlsx export failed: {err}")))?;
    sheet
        .autofilter(0, 0, records.len() as u32, 7)
        .map_err(|err| ApiError::internal(format!("xlsx export failed: {err}")))?;
    workbook
        .save_to_buffer()
        .map_err(|err| ApiError::internal(format!("xlsx export failed: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str) -> StoredAttendance {
        StoredAttendance {
            device_ip: "192.168.1.201".to_string(),
            device_port: 4370,
            user_id_on_device: "1".to_string(),
            user_name: Some(name.to_string()),
            timestamp: "2026-12-23 08:01:00".to_string(),
            status: 1,
            punch: 0,
            source: "live".to_string(),
            created_at: "2026-12-23T01:01:00Z".to_string(),
            modified_at: "2026-12-23T01:01:00Z".to_string(),
            created_by: "admin".to_string(),
            modified_by: "admin".to_string(),
        }
    }

    #[test]
    fn csv_has_bom_header_and_escaping() {
        let csv = attendance_csv(&[record("Nguyễn, Văn A")]);
        assert!(csv.starts_with(b"\xEF\xBB\xBF"));
        let text = String::from_utf8(csv).unwrap();
        assert!(text.contains("timestamp,device_ip,device_port,user_id"));
        assert!(text.contains("\"Nguyễn, Văn A\""));
        assert!(text.contains("2026-12-23 08:01:00,192.168.1.201,4370,1"));
    }

    #[test]
    fn xlsx_is_a_zip_workbook() {
        let bytes = attendance_xlsx(&[record("An")]).unwrap();
        // xlsx is a zip archive: PK\x03\x04 magic.
        assert!(bytes.starts_with(b"PK\x03\x04"));
        assert!(bytes.len() > 1_000);
    }
}
