//! Shift-aware daily attendance aggregation derived from raw punch timestamps.
//!
//! All timestamps are device wall-clock strings (`YYYY-MM-DD HH:MM:SS`);
//! no timezone conversion is ever performed.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::Serialize;

const TIMESTAMP_FMT: &str = "%Y-%m-%d %H:%M:%S";
const DATE_FMT: &str = "%Y-%m-%d";
const TIME_HM_FMT: &str = "%H:%M";

const SHIFT_BREAK_MINUTES: i64 = 60;
const SHIFT_BREAK_THRESHOLD_MINUTES: i64 = 240;
const SHIFT_2_OVERNIGHT_MAX_HOURS: i64 = 13;

const fn time(hour: u32, min: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hour, min, 0).expect("valid constant time")
}

const SHIFT_1_CHECKIN_START: NaiveTime = time(4, 30);
const SHIFT_ONLY_CA1_START: NaiveTime = time(4, 0);
const SHIFT_1_OFFICE_AMBIGUOUS_START: NaiveTime = time(6, 30);
const SHIFT_1_OFFICE_SPLIT: NaiveTime = time(6, 45);
const SHIFT_1_OFFICE_AMBIGUOUS_END: NaiveTime = time(7, 15);
const SHIFT_1_OFFICE_CHECKOUT_SPLIT: NaiveTime = time(15, 45);
const SHIFT_2_CHECKIN_START: NaiveTime = time(12, 0);
const SHIFT_3_CHECKIN_START: NaiveTime = time(19, 0);
const SHIFT_ONLY_CA3_START: NaiveTime = time(20, 0);
const OFFICE_SATURDAY_END: NaiveTime = time(11, 30);
const OFFICE_SATURDAY_LUNCH_CUTOFF: NaiveTime = time(13, 0);
const SHIFT_3_CHECKOUT_CUTOFF: NaiveTime = time(10, 30);

/// Schedule mode chosen by a user when evaluating daily shifts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ScheduleType {
    Office,
    Shift,
}

impl ScheduleType {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "OFFICE" => Some(Self::Office),
            "SHIFT" => Some(Self::Shift),
            _ => None,
        }
    }
}

/// Shift classification for one daily attendance session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ShiftCode {
    #[serde(rename = "OFFICE")]
    Office,
    #[serde(rename = "SHIFT_1")]
    Shift1,
    #[serde(rename = "SHIFT_2")]
    Shift2,
    #[serde(rename = "SHIFT_3")]
    Shift3,
}

impl ShiftCode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "OFFICE" => Some(Self::Office),
            "SHIFT_1" => Some(Self::Shift1),
            "SHIFT_2" => Some(Self::Shift2),
            "SHIFT_3" => Some(Self::Shift3),
            _ => None,
        }
    }

    fn start_time(self) -> NaiveTime {
        match self {
            Self::Office => time(7, 30),
            Self::Shift1 => time(6, 0),
            Self::Shift2 => time(14, 0),
            Self::Shift3 => time(22, 0),
        }
    }

    fn end_time(self) -> NaiveTime {
        match self {
            Self::Office => time(16, 30),
            Self::Shift1 => time(15, 0),
            Self::Shift2 => time(23, 0),
            Self::Shift3 => time(7, 0),
        }
    }

    fn crosses_midnight(self) -> bool {
        self == Self::Shift3
    }

    fn resolve_start(self, work_date: NaiveDate) -> NaiveDateTime {
        work_date.and_time(self.start_time())
    }

    fn resolve_end(self, work_date: NaiveDate) -> NaiveDateTime {
        if self == Self::Office && work_date.weekday() == Weekday::Sat {
            return work_date.and_time(OFFICE_SATURDAY_END);
        }
        let end_date = if self.crosses_midnight() {
            work_date.succ_opt().unwrap_or(work_date)
        } else {
            work_date
        };
        end_date.and_time(self.end_time())
    }
}

/// Attendance punctuality / completeness status for one day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DailyStatus {
    OnTime,
    Late,
    EarlyLeave,
    LateAndEarly,
    SinglePunch,
}

/// One shift-aware daily attendance row.
#[derive(Debug, Clone, Serialize)]
pub struct DailyAttendanceRow {
    pub user_id_on_device: String,
    pub user_name: Option<String>,
    pub work_date: String,
    pub shift: ShiftCode,
    pub shift_start: String,
    pub shift_end: String,
    pub crosses_midnight: bool,
    pub check_in: String,
    pub check_out: Option<String>,
    pub punch_count: usize,
    pub break_minutes: i64,
    pub work_minutes: i64,
    pub late_minutes: i64,
    pub early_leave_minutes: i64,
    pub status: DailyStatus,
}

/// Inclusive timestamp window to fetch from `attendance_records` so overnight
/// shifts straddling `from_date` / `to_date` pair accurately.
pub fn fetch_bounds(
    from_date: NaiveDate,
    to_date: NaiveDate,
    schedule_type: Option<ScheduleType>,
) -> (String, String) {
    if schedule_type == Some(ScheduleType::Office) {
        return (
            from_date
                .and_time(time(0, 0))
                .format(TIMESTAMP_FMT)
                .to_string(),
            to_date
                .and_time(NaiveTime::from_hms_opt(23, 59, 59).expect("valid time"))
                .format(TIMESTAMP_FMT)
                .to_string(),
        );
    }
    let from = from_date
        .pred_opt()
        .unwrap_or(from_date)
        .and_time(SHIFT_3_CHECKIN_START)
        .format(TIMESTAMP_FMT)
        .to_string();
    let to = to_date
        .succ_opt()
        .unwrap_or(to_date)
        .and_time(SHIFT_3_CHECKOUT_CUTOFF)
        .format(TIMESTAMP_FMT)
        .to_string();
    (from, to)
}

/// Group raw `(user_id, timestamp)` punches into daily shift sessions sorted
/// by `work_date DESC, user_id_on_device ASC`.
pub fn build_daily_rows(
    punches: Vec<(String, String)>,
    names: &HashMap<String, String>,
    from_date: NaiveDate,
    to_date: NaiveDate,
    schedule_type: Option<ScheduleType>,
    override_shift: Option<ShiftCode>,
    shift_filter: Option<ShiftCode>,
) -> Vec<DailyAttendanceRow> {
    if punches.is_empty() {
        return Vec::new();
    }
    let mut by_user: HashMap<String, Vec<NaiveDateTime>> = HashMap::new();
    for (uid, raw_ts) in punches {
        if uid.trim().is_empty() {
            continue;
        }
        if let Ok(ts) = NaiveDateTime::parse_from_str(raw_ts.trim(), TIMESTAMP_FMT) {
            by_user.entry(uid).or_default().push(ts);
        }
    }
    let mut rows = Vec::new();
    for (uid, mut user_punches) in by_user {
        user_punches.sort_unstable();
        let user_name = names.get(&uid).cloned();
        collect_user_rows(
            &uid,
            user_name.as_deref(),
            &user_punches,
            from_date,
            to_date,
            schedule_type,
            override_shift,
            shift_filter,
            &mut rows,
        );
    }
    rows.sort_by(|a, b| {
        b.work_date
            .cmp(&a.work_date)
            .then_with(|| a.user_id_on_device.cmp(&b.user_id_on_device))
    });
    rows
}

#[allow(clippy::too_many_arguments)]
fn collect_user_rows(
    user_id: &str,
    user_name: Option<&str>,
    punches: &[NaiveDateTime],
    from_date: NaiveDate,
    to_date: NaiveDate,
    schedule_type: Option<ScheduleType>,
    override_shift: Option<ShiftCode>,
    shift_filter: Option<ShiftCode>,
    out: &mut Vec<DailyAttendanceRow>,
) {
    let mut index = 0;
    let total = punches.len();
    let office_only = schedule_type == Some(ScheduleType::Office);
    let shift_only = schedule_type == Some(ScheduleType::Shift);
    let ca3_start = if shift_only {
        SHIFT_ONLY_CA3_START
    } else {
        SHIFT_3_CHECKIN_START
    };
    let ca1_start = if shift_only {
        SHIFT_ONLY_CA1_START
    } else {
        SHIFT_1_CHECKIN_START
    };

    while index < total {
        let first = punches[index];
        let work_date = first.date();
        let first_time = first.time();
        let mut end_exclusive = index + 1;

        if office_only {
            while end_exclusive < total && punches[end_exclusive].date() == work_date {
                end_exclusive += 1;
            }
        } else if first_time >= ca3_start
            && (override_shift.is_none() || override_shift == Some(ShiftCode::Shift3))
        {
            let cutoff = work_date
                .succ_opt()
                .unwrap_or(work_date)
                .and_time(SHIFT_3_CHECKOUT_CUTOFF);
            while end_exclusive < total && punches[end_exclusive] <= cutoff {
                end_exclusive += 1;
            }
        } else if first_time < ca1_start {
            let morning_cutoff = work_date.and_time(SHIFT_3_CHECKOUT_CUTOFF);
            while end_exclusive < total && punches[end_exclusive] <= morning_cutoff {
                end_exclusive += 1;
            }
        } else {
            let allow_next_day_tail = first_time >= SHIFT_2_CHECKIN_START;
            let next_date = work_date.succ_opt().unwrap_or(work_date);
            while end_exclusive < total {
                let candidate = punches[end_exclusive];
                let candidate_date = candidate.date();
                if candidate_date == work_date {
                    end_exclusive += 1;
                    continue;
                }
                if allow_next_day_tail
                    && candidate_date == next_date
                    && candidate.time() < ca1_start
                    && candidate.signed_duration_since(first).num_hours()
                        <= SHIFT_2_OVERNIGHT_MAX_HOURS
                {
                    end_exclusive += 1;
                    continue;
                }
                break;
            }
        }

        if work_date >= from_date && work_date <= to_date {
            let row = build_row(
                user_id,
                user_name,
                work_date,
                &punches[index..end_exclusive],
                schedule_type,
                override_shift,
            );
            if shift_filter.is_none_or(|target| row.shift == target) {
                out.push(row);
            }
        }
        index = end_exclusive;
    }
}

fn build_row(
    user_id: &str,
    user_name: Option<&str>,
    work_date: NaiveDate,
    session: &[NaiveDateTime],
    schedule_type: Option<ScheduleType>,
    override_shift: Option<ShiftCode>,
) -> DailyAttendanceRow {
    let check_in_time = session[0];
    let punch_count = session.len();
    let check_out_time = (punch_count > 1).then(|| session[punch_count - 1]);
    let shift = resolve_shift(
        schedule_type,
        override_shift,
        check_in_time,
        check_out_time,
        punch_count,
    );
    let shift_start = shift.resolve_start(work_date);
    let shift_end = shift.resolve_end(work_date);
    let late_minutes = check_in_time
        .signed_duration_since(shift_start)
        .num_minutes()
        .max(0);
    let shift_start_label = shift.start_time().format(TIME_HM_FMT).to_string();
    let shift_end_label = shift_end.time().format(TIME_HM_FMT).to_string();

    let Some(check_out) = check_out_time else {
        return DailyAttendanceRow {
            user_id_on_device: user_id.to_string(),
            user_name: user_name.map(str::to_string),
            work_date: work_date.format(DATE_FMT).to_string(),
            shift,
            shift_start: shift_start_label,
            shift_end: shift_end_label,
            crosses_midnight: shift.crosses_midnight(),
            check_in: check_in_time.format(TIMESTAMP_FMT).to_string(),
            check_out: None,
            punch_count,
            break_minutes: 0,
            work_minutes: 0,
            late_minutes,
            early_leave_minutes: 0,
            status: DailyStatus::SinglePunch,
        };
    };

    let span_minutes = check_out
        .signed_duration_since(check_in_time)
        .num_minutes()
        .max(0);
    let break_minutes = resolve_break_minutes(shift, work_date, check_out, span_minutes);
    let work_minutes = (span_minutes - break_minutes).max(0);
    let early_leave_minutes = shift_end
        .signed_duration_since(check_out)
        .num_minutes()
        .max(0);
    let status = resolve_status(late_minutes, early_leave_minutes);

    DailyAttendanceRow {
        user_id_on_device: user_id.to_string(),
        user_name: user_name.map(str::to_string),
        work_date: work_date.format(DATE_FMT).to_string(),
        shift,
        shift_start: shift_start_label,
        shift_end: shift_end_label,
        crosses_midnight: shift.crosses_midnight(),
        check_in: check_in_time.format(TIMESTAMP_FMT).to_string(),
        check_out: Some(check_out.format(TIMESTAMP_FMT).to_string()),
        punch_count,
        break_minutes,
        work_minutes,
        late_minutes,
        early_leave_minutes,
        status,
    }
}

fn resolve_break_minutes(
    shift: ShiftCode,
    work_date: NaiveDate,
    check_out: NaiveDateTime,
    span_minutes: i64,
) -> i64 {
    if span_minutes <= SHIFT_BREAK_THRESHOLD_MINUTES {
        return 0;
    }
    if shift == ShiftCode::Office
        && work_date.weekday() == Weekday::Sat
        && check_out.time() <= OFFICE_SATURDAY_LUNCH_CUTOFF
    {
        return 0;
    }
    SHIFT_BREAK_MINUTES
}

fn resolve_shift(
    schedule_type: Option<ScheduleType>,
    override_shift: Option<ShiftCode>,
    check_in: NaiveDateTime,
    check_out: Option<NaiveDateTime>,
    punch_count: usize,
) -> ShiftCode {
    if schedule_type == Some(ScheduleType::Office) {
        return ShiftCode::Office;
    }
    if let Some(shift) = override_shift {
        return shift;
    }
    if schedule_type == Some(ScheduleType::Shift) {
        return detect_three_shift_only(check_in);
    }
    detect_shift(check_in, check_out, punch_count)
}

fn detect_three_shift_only(check_in: NaiveDateTime) -> ShiftCode {
    let in_time = check_in.time();
    if in_time >= SHIFT_ONLY_CA3_START || in_time < SHIFT_ONLY_CA1_START {
        return ShiftCode::Shift3;
    }
    if in_time >= SHIFT_2_CHECKIN_START {
        return ShiftCode::Shift2;
    }
    ShiftCode::Shift1
}

fn detect_shift(
    check_in: NaiveDateTime,
    check_out: Option<NaiveDateTime>,
    punch_count: usize,
) -> ShiftCode {
    let in_time = check_in.time();
    if in_time >= SHIFT_3_CHECKIN_START || in_time < SHIFT_1_CHECKIN_START {
        return ShiftCode::Shift3;
    }
    if in_time >= SHIFT_2_CHECKIN_START {
        return ShiftCode::Shift2;
    }
    if in_time >= SHIFT_1_OFFICE_AMBIGUOUS_START
        && in_time <= SHIFT_1_OFFICE_AMBIGUOUS_END
        && punch_count >= 2
    {
        if let Some(out) = check_out {
            if check_in.date().weekday() == Weekday::Sat
                && out.time() <= OFFICE_SATURDAY_LUNCH_CUTOFF
            {
                return ShiftCode::Office;
            }
            if out.time() <= SHIFT_1_OFFICE_CHECKOUT_SPLIT {
                return ShiftCode::Shift1;
            }
            return ShiftCode::Office;
        }
    }
    if in_time <= SHIFT_1_OFFICE_SPLIT {
        ShiftCode::Shift1
    } else {
        ShiftCode::Office
    }
}

fn resolve_status(late_minutes: i64, early_leave_minutes: i64) -> DailyStatus {
    match (late_minutes > 0, early_leave_minutes > 0) {
        (true, true) => DailyStatus::LateAndEarly,
        (true, false) => DailyStatus::Late,
        (false, true) => DailyStatus::EarlyLeave,
        (false, false) => DailyStatus::OnTime,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn p(uid: &str, ts: &str) -> (String, String) {
        (uid.to_string(), ts.to_string())
    }

    fn names(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn office_on_time_deducts_break() {
        let rows = build_daily_rows(
            vec![
                p("00123456", "2026-12-24 07:25:00"),
                p("00123456", "2026-12-24 16:35:00"),
            ],
            &names(&[("00123456", "An")]),
            d(2026, 12, 1),
            d(2026, 12, 31),
            None,
            None,
            None,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].shift, ShiftCode::Office);
        assert_eq!(rows[0].shift_start, "07:30");
        assert_eq!(rows[0].shift_end, "16:30");
        assert!(!rows[0].crosses_midnight);
        assert_eq!(rows[0].break_minutes, 60);
        assert_eq!(rows[0].work_minutes, 490);
        assert_eq!(rows[0].status, DailyStatus::OnTime);
    }

    #[test]
    fn office_late_and_early() {
        let rows = build_daily_rows(
            vec![
                p("00123456", "2026-12-24 07:45:00"),
                p("00123456", "2026-12-24 16:10:00"),
            ],
            &HashMap::new(),
            d(2026, 12, 24),
            d(2026, 12, 24),
            None,
            None,
            None,
        );
        assert_eq!(rows[0].late_minutes, 15);
        assert_eq!(rows[0].early_leave_minutes, 20);
        assert_eq!(rows[0].work_minutes, 445);
        assert_eq!(rows[0].status, DailyStatus::LateAndEarly);
    }

    #[test]
    fn shift1_and_borderline_office_split_by_checkout() {
        let rows = build_daily_rows(
            vec![
                p("00000001", "2026-12-24 06:50:00"),
                p("00000001", "2026-12-24 15:02:00"),
                p("00000002", "2026-12-24 06:40:00"),
                p("00000002", "2026-12-24 16:35:00"),
            ],
            &HashMap::new(),
            d(2026, 12, 24),
            d(2026, 12, 24),
            None,
            None,
            None,
        );
        assert_eq!(rows[0].user_id_on_device, "00000001");
        assert_eq!(rows[0].shift, ShiftCode::Shift1);
        assert_eq!(rows[0].late_minutes, 50);
        assert_eq!(rows[0].status, DailyStatus::Late);
        assert_eq!(rows[1].user_id_on_device, "00000002");
        assert_eq!(rows[1].shift, ShiftCode::Office);
        assert_eq!(rows[1].status, DailyStatus::OnTime);
    }

    #[test]
    fn shift2_and_shift3_consecutive_overnight() {
        let s2 = build_daily_rows(
            vec![
                p("00123456", "2026-12-24 13:55:00"),
                p("00123456", "2026-12-24 23:05:00"),
            ],
            &HashMap::new(),
            d(2026, 12, 24),
            d(2026, 12, 24),
            None,
            None,
            None,
        );
        assert_eq!(s2.len(), 1);
        assert_eq!(s2[0].shift, ShiftCode::Shift2);
        assert_eq!(s2[0].work_minutes, 490);

        let s3 = build_daily_rows(
            vec![
                p("00123456", "2026-12-24 21:55:00"),
                p("00123456", "2026-12-25 07:05:00"),
                p("00123456", "2026-12-25 21:58:00"),
                p("00123456", "2026-12-26 07:02:00"),
            ],
            &HashMap::new(),
            d(2026, 12, 24),
            d(2026, 12, 26),
            None,
            None,
            None,
        );
        assert_eq!(s3.len(), 2);
        assert_eq!(s3[0].work_date, "2026-12-25");
        assert_eq!(s3[0].check_out.as_deref(), Some("2026-12-26 07:02:00"));
        assert!(s3[0].crosses_midnight);
        assert_eq!(s3[1].work_date, "2026-12-24");
        assert_eq!(s3[1].work_minutes, 490);
    }

    #[test]
    fn boundary_window_and_single_punch_and_short_span() {
        let boundary = build_daily_rows(
            vec![
                p("00123456", "2026-11-30 21:55:00"),
                p("00123456", "2026-12-01 07:05:00"),
                p("00123456", "2026-12-31 21:50:00"),
                p("00123456", "2027-01-01 07:05:00"),
            ],
            &HashMap::new(),
            d(2026, 12, 1),
            d(2026, 12, 31),
            None,
            None,
            None,
        );
        assert_eq!(boundary.len(), 1);
        assert_eq!(boundary[0].work_date, "2026-12-31");

        let short = build_daily_rows(
            vec![
                p("00123456", "2026-12-24 07:30:00"),
                p("00123456", "2026-12-24 10:30:00"),
            ],
            &HashMap::new(),
            d(2026, 12, 24),
            d(2026, 12, 24),
            None,
            None,
            None,
        );
        assert_eq!(short[0].break_minutes, 0);
        assert_eq!(short[0].work_minutes, 180);

        let single = build_daily_rows(
            vec![p("00123456", "2026-12-24 06:55:00")],
            &HashMap::new(),
            d(2026, 12, 24),
            d(2026, 12, 24),
            None,
            Some(ShiftCode::Shift1),
            None,
        );
        assert!(single[0].check_out.is_none());
        assert_eq!(single[0].late_minutes, 55);
        assert_eq!(single[0].status, DailyStatus::SinglePunch);
    }

    #[test]
    fn schedule_modes_and_saturday_office_four_hours() {
        let office_forced = build_daily_rows(
            vec![
                p("00123456", "2026-12-24 06:40:00"),
                p("00123456", "2026-12-24 15:10:00"),
            ],
            &HashMap::new(),
            d(2026, 12, 24),
            d(2026, 12, 24),
            Some(ScheduleType::Office),
            Some(ShiftCode::Shift1),
            None,
        );
        assert_eq!(office_forced[0].shift, ShiftCode::Office);
        assert_eq!(office_forced[0].early_leave_minutes, 80);

        let shifts_only = build_daily_rows(
            vec![
                p("00000001", "2026-12-24 07:35:00"),
                p("00000001", "2026-12-24 15:05:00"),
                p("00000002", "2026-12-24 13:55:00"),
                p("00000002", "2026-12-24 23:05:00"),
                p("00000003", "2026-12-24 21:55:00"),
                p("00000003", "2026-12-25 07:05:00"),
            ],
            &HashMap::new(),
            d(2026, 12, 24),
            d(2026, 12, 25),
            Some(ScheduleType::Shift),
            None,
            None,
        );
        assert_eq!(shifts_only.len(), 3);
        assert_eq!(shifts_only[0].shift, ShiftCode::Shift1);
        assert_eq!(shifts_only[0].late_minutes, 95);
        assert_eq!(shifts_only[1].shift, ShiftCode::Shift2);
        assert_eq!(shifts_only[2].shift, ShiftCode::Shift3);

        let sat = d(2026, 12, 26);
        let sat_ok = build_daily_rows(
            vec![
                p("00000001", "2026-12-26 07:25:00"),
                p("00000001", "2026-12-26 11:35:00"),
            ],
            &HashMap::new(),
            sat,
            sat,
            Some(ScheduleType::Office),
            None,
            None,
        );
        assert_eq!(sat_ok[0].shift_end, "11:30");
        assert_eq!(sat_ok[0].break_minutes, 0);
        assert_eq!(sat_ok[0].work_minutes, 250);
        assert_eq!(sat_ok[0].status, DailyStatus::OnTime);

        let sat_ot = build_daily_rows(
            vec![
                p("00000001", "2026-12-26 07:30:00"),
                p("00000001", "2026-12-26 16:30:00"),
            ],
            &HashMap::new(),
            sat,
            sat,
            Some(ScheduleType::Office),
            None,
            None,
        );
        assert_eq!(sat_ot[0].break_minutes, 60);
        assert_eq!(sat_ot[0].work_minutes, 480);
    }

    #[test]
    fn fetch_bounds_match_schedule_mode() {
        assert_eq!(
            fetch_bounds(d(2026, 12, 1), d(2026, 12, 31), Some(ScheduleType::Office)),
            (
                "2026-12-01 00:00:00".to_string(),
                "2026-12-31 23:59:59".to_string()
            )
        );
        assert_eq!(
            fetch_bounds(d(2026, 12, 1), d(2026, 12, 31), Some(ScheduleType::Shift)),
            (
                "2026-11-30 19:00:00".to_string(),
                "2027-01-01 10:30:00".to_string()
            )
        );
    }
}
