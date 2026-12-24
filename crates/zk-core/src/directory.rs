//! Resolving attendance user ids against the device user directory.
//!
//! Some firmware (observed on the ABS880 / iClock 880 platform)
//! stores the *internal uid* — the sequential index assigned when a
//! user is enrolled — in the first field of its 16-byte attendance
//! records, instead of the employee PIN (`user_id`). Read naively,
//! every punch from such a device carries a meaningless 3-4 digit
//! "code". The user directory (`get_users`) carries both values, so
//! a record id can be resolved back to the real employee code:
//!
//! 1. If the record id exactly matches a directory `user_id`, it is
//!    already a real code and is kept as-is. This wins over a uid
//!    collision (another user whose uid happens to equal that code).
//! 2. Else, if the record id is numeric and matches a directory
//!    user's `uid`, it is replaced with that user's `user_id`.
//! 3. Otherwise the record id is kept unchanged, so genuinely
//!    unknown codes stay visible as anomalies instead of being
//!    silently attributed to someone else.

use std::collections::BTreeMap;

/// Lookup tables built once from a device's user directory.
#[derive(Debug, Default)]
pub struct UserDirectory {
    /// `user_id` -> display name.
    name_by_user_id: BTreeMap<String, String>,
    /// internal `uid` -> (`user_id`, display name).
    by_uid: BTreeMap<u32, (String, String)>,
}

impl UserDirectory {
    /// Build from `(uid, user_id, name)` directory entries.
    ///
    /// Entries with an empty `user_id` are skipped (there is no real
    /// code to resolve to). On duplicate `user_id`/`uid` values the
    /// first entry wins.
    pub fn from_entries<'a>(entries: impl IntoIterator<Item = (u32, &'a str, &'a str)>) -> Self {
        let mut directory = Self::default();
        for (uid, user_id, name) in entries {
            if user_id.is_empty() {
                continue;
            }
            directory
                .name_by_user_id
                .entry(user_id.to_string())
                .or_insert_with(|| name.to_string());
            directory
                .by_uid
                .entry(uid)
                .or_insert_with(|| (user_id.to_string(), name.to_string()));
        }
        directory
    }

    /// Resolve one attendance record's raw user id to
    /// `(employee code, display name)` per the rules above. The
    /// name is empty when the code is not in the directory.
    pub fn resolve(&self, record_user_id: &str) -> (String, String) {
        if let Some(name) = self.name_by_user_id.get(record_user_id) {
            return (record_user_id.to_string(), name.clone());
        }
        if let Ok(uid) = record_user_id.parse::<u32>() {
            if let Some((user_id, name)) = self.by_uid.get(&uid) {
                return (user_id.clone(), name.clone());
            }
        }
        (record_user_id.to_string(), String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory() -> UserDirectory {
        UserDirectory::from_entries([
            (734, "00123456", "Nguyen Van A"),
            (735, "00123457", "Tran Thi B"),
            // A real (short, legacy) PIN that collides with uid 734's
            // neighbour below: direct match must win over uid lookup.
            (900, "735", "Legacy Pin User"),
            (901, "NV001", "Non Numeric"),
        ])
    }

    #[test]
    fn direct_user_id_match_is_kept() {
        let (user_id, name) = directory().resolve("00123456");
        assert_eq!(user_id, "00123456");
        assert_eq!(name, "Nguyen Van A");
    }

    #[test]
    fn direct_match_wins_over_uid_collision() {
        // "735" is both a real PIN (uid 900) and the uid of
        // 00123457; the real PIN wins.
        let (user_id, name) = directory().resolve("735");
        assert_eq!(user_id, "735");
        assert_eq!(name, "Legacy Pin User");
    }

    #[test]
    fn internal_uid_maps_to_employee_code() {
        // ABS880-style record: raw id is the internal uid.
        let (user_id, name) = directory().resolve("734");
        assert_eq!(user_id, "00123456");
        assert_eq!(name, "Nguyen Van A");
    }

    #[test]
    fn unmatched_numeric_id_is_kept() {
        let (user_id, name) = directory().resolve("856");
        assert_eq!(user_id, "856");
        assert_eq!(name, "");
    }

    #[test]
    fn non_numeric_id_is_kept() {
        let directory = directory();
        assert_eq!(directory.resolve("NV001").0, "NV001");
        let (user_id, name) = directory.resolve("UNKNOWN");
        assert_eq!(user_id, "UNKNOWN");
        assert_eq!(name, "");
    }

    #[test]
    fn empty_directory_keeps_everything() {
        let directory = UserDirectory::default();
        assert_eq!(directory.resolve("734").0, "734");
    }
}
