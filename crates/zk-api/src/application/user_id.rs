//! Employee-code normalization.
//!
//! Some ZKTeco firmware reports attendance records with a numeric
//! user id (u32 in the protocol), so a code registered as `00123456`
//! arrives as `123456` — while the employee directory on the same
//! device keeps the full string form. Left alone, punches never join
//! to employees and never match external systems keyed by the full
//! code (e.g. an HR `employeeCode` of 8 digits).
//!
//! [`normalize_user_id`] left-pads all-digit ids with zeros to a
//! configured width (`ZK_USER_ID_WIDTH`, default 8, `0` disables) —
//! but only when the id is at most two digits short of the width
//! (6 or 7 digits for width 8). Much shorter ids (`734`, `310`) are
//! NOT padded: no real employee code is that short, so they signal
//! a device/enrollment anomaly and must stay visible as-is for
//! investigation instead of being silently turned into a plausible
//! but fake employee. Non-numeric ids and ids already at/over the
//! width are likewise untouched, so alphanumeric schemes keep
//! working.

/// Default employee-code width when `ZK_USER_ID_WIDTH` is unset.
pub const DEFAULT_USER_ID_WIDTH: usize = 8;

/// Largest accepted width (`ZK_USER_ID_WIDTH` range is `0..=32`).
pub const MAX_USER_ID_WIDTH: usize = 32;

/// Pad an all-digit `user_id` with leading zeros to `width` chars,
/// but only when it is at most two digits short of the width
/// (`width - 2 <= len < width`; for width 8 that is 6 or 7 digits).
/// Width 0, non-numeric ids, ids already long enough, and ids much
/// shorter than the width (anomalies that must stay visible) pass
/// through unchanged. For width <= 2 the minimum length is 1, so
/// any shorter numeric id pads.
pub fn normalize_user_id(user_id: &str, width: usize) -> String {
    let min_len = width.saturating_sub(2).max(1);
    if width == 0
        || user_id.len() >= width
        || user_id.len() < min_len
        || !user_id.bytes().all(|b| b.is_ascii_digit())
    {
        return user_id.to_string();
    }
    format!("{user_id:0>width$}")
}

/// Normalize a whole `(user_id, name)` directory for persistence.
pub fn normalize_users(users: Vec<(String, String)>, width: usize) -> Vec<(String, String)> {
    users
        .into_iter()
        .map(|(user_id, name)| (normalize_user_id(&user_id, width), name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_six_and_seven_digit_ids_to_eight() {
        assert_eq!(normalize_user_id("123456", 8), "00123456");
        assert_eq!(normalize_user_id("1234567", 8), "01234567");
    }

    #[test]
    fn leaves_short_anomalous_ids_unchanged() {
        // No real 8-digit scheme has codes this short; keep them
        // visible for error investigation instead of inventing an
        // employee.
        assert_eq!(normalize_user_id("734", 8), "734");
        assert_eq!(normalize_user_id("310", 8), "310");
        assert_eq!(normalize_user_id("179", 8), "179");
        assert_eq!(normalize_user_id("12345", 8), "12345");
        assert_eq!(normalize_user_id("1", 8), "1");
    }

    #[test]
    fn leaves_full_or_longer_ids_untouched() {
        assert_eq!(normalize_user_id("00000734", 8), "00000734");
        assert_eq!(normalize_user_id("00123456", 8), "00123456");
        assert_eq!(normalize_user_id("123456789", 8), "123456789");
    }

    #[test]
    fn leaves_non_numeric_ids_untouched() {
        assert_eq!(normalize_user_id("NV12", 8), "NV12");
        assert_eq!(normalize_user_id("12345A", 8), "12345A");
        assert_eq!(normalize_user_id("", 8), "");
        assert_eq!(normalize_user_id(" 123456", 8), " 123456");
    }

    #[test]
    fn width_zero_disables_padding() {
        assert_eq!(normalize_user_id("123456", 0), "123456");
        assert_eq!(normalize_user_id("734", 0), "734");
    }

    #[test]
    fn small_widths_pad_any_shorter_numeric_id() {
        assert_eq!(normalize_user_id("7", 2), "07");
        assert_eq!(normalize_user_id("7", 1), "7");
        assert_eq!(normalize_user_id("1234", 6), "001234");
        assert_eq!(normalize_user_id("123", 6), "123");
    }
}
