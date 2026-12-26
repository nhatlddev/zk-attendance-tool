//! Multi-language UI strings.
//!
//! Each language is a sorted `(key, text)` table generated from the web
//! dashboard locale (plus a few desktop-only keys), so both frontends
//! share translations. Templates use `{name}` placeholders filled by
//! [`Bundle::tf`].

use zk_core::Language;

pub mod en;
pub mod vi;
pub mod zh_cn;
pub mod zh_tw;

/// Lookup table of one language.
#[derive(Debug, Clone, Copy)]
pub struct Bundle {
    entries: &'static [(&'static str, &'static str)],
}

impl Bundle {
    /// Translated text for `key` (the key itself when missing).
    pub fn get(&self, key: &'static str) -> &'static str {
        match self.entries.binary_search_by(|(k, _)| k.cmp(&key)) {
            Ok(index) => self.entries[index].1,
            Err(_) => key,
        }
    }

    /// Translated template with `{name}` placeholders replaced.
    pub fn tf(&self, key: &'static str, vars: &[(&str, &str)]) -> String {
        let mut out = self.get(key).to_string();
        for (name, value) in vars {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }
}

/// Bundle for a language.
pub fn bundle(language: Language) -> Bundle {
    Bundle {
        entries: match language {
            Language::Vi => vi::ENTRIES,
            Language::En => en::ENTRIES,
            Language::ZhCn => zh_cn::ENTRIES,
            Language::ZhTw => zh_tw::ENTRIES,
        },
    }
}

/// Native name of a language, shown in pickers.
pub fn language_name(language: Language) -> &'static str {
    match language {
        Language::Vi => "Tiếng Việt",
        Language::En => "English",
        Language::ZhCn => "简体中文",
        Language::ZhTw => "繁體中文",
    }
}
