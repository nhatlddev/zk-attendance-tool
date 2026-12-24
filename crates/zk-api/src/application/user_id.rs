//! Employee-code normalization.
//!
//! Some ZKTeco firmware reports attendance records with a numeric
//! user id (u32 in the protocol), so a code registered as `00000734`
//! arrives as `734` — while the employee directory on the same device
//! keeps the full string form. Left alone, punches never join to
//! employees and never match external systems keyed by the full code
//! (e.g. an HR `employeeCode` of 8 digits).
//!
//! [`normalize_user_id`] left-pads all-digit ids with zeros to a
//! configured width (`ZK_USER_ID_WIDTH`, default 8, `0` disables).
//! Non-numeric ids and ids already at/over the width are untouched,
//! so alphanumeric code schemes keep working.

/// Default employee-code width when `ZK_USER_ID_WIDTH` is unset.
pub const DEFAULT_USER_ID_WIDTH: usize = 8;

/// Largest accepted width (`ZK_USER_ID_WIDTH` range is `0..=32`).
pub const MAX_USER_ID_WIDTH: usize = 32;

/// Pad an all-digit `user_id` with leading zeros to `width` chars.
/// Width 0, non-numeric ids, and ids already long enough pass through
/// unchanged.
pub fn normalize_user_id(user_id: &str, width: usize) -> String {
    if width == 0
        || user_id.len() >= width
        || user_id.is_empty()
        || !user_id.bytes().all(|b| b.is_ascii_digit())
    {
        return user_id.to_string();
    }
    format!("{user_id:0>width$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_numeric_ids_to_width() {
        assert_eq!(normalize_user_id("734", 8), "00000734");
        assert_eq!(normalize_user_id("1146", 8), "00001146");
        assert_eq!(normalize_user_id("310", 8), "00000310");
        assert_eq!(normalize_user_id("1234567", 8), "01234567");
    }

    #[test]
    fn leaves_full_or_longer_ids_untouched() {
        assert_eq!(normalize_user_id("00000734", 8), "00000734");
        assert_eq!(normalize_user_id("123456789", 8), "123456789");
    }

    #[test]
    fn leaves_non_numeric_ids_untouched() {
        assert_eq!(normalize_user_id("NV734", 8), "NV734");
        assert_eq!(normalize_user_id("734A", 8), "734A");
        assert_eq!(normalize_user_id("", 8), "");
        assert_eq!(normalize_user_id(" 734", 8), " 734");
    }

    #[test]
    fn width_zero_disables_padding() {
        assert_eq!(normalize_user_id("734", 0), "734");
    }
}
