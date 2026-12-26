//! Load system fonts: Latin/Vietnamese Regular + SemiBold + crisp Monospace
//! plus one compact CJK fallback (`msyh.ttc` / Noto Sans CJK) so Chinese
//! locale labels and employee names render cleanly from first launch.
//! Traditional Chinese (`msjh.ttc`) loads lazily only when `ZhTw` is chosen.

use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};
use zk_core::Language;

/// Named font family for crisp headings, stat values and table headers.
pub const SEMIBOLD: &str = "semibold";

/// Latin + Vietnamese Regular candidates (highest priority).
const LATIN_REGULAR: [&str; 4] = [
    "C:/Windows/Fonts/segoeui.ttf",
    "C:/Windows/Fonts/tahoma.ttf",
    "C:/Windows/Fonts/arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

/// Latin + Vietnamese SemiBold / Bold candidates.
const LATIN_SEMIBOLD: [&str; 4] = [
    "C:/Windows/Fonts/seguisb.ttf",
    "C:/Windows/Fonts/segoeuib.ttf",
    "C:/Windows/Fonts/arialbd.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
];

/// Crisp monospace candidates for timestamps, IDs, IP:port and live feed.
const MONOSPACE_CANDIDATES: [&str; 4] = [
    "C:/Windows/Fonts/CascadiaMono.ttf",
    "C:/Windows/Fonts/consola.ttf",
    "C:/Windows/Fonts/lucon.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
];

/// Primary CJK fallback loaded at startup (covers both 简体中文 and 繁體中文).
const CJK_BASE: [(&str, u32); 2] = [
    ("C:/Windows/Fonts/msyh.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
];

/// Preferred Traditional Chinese font loaded lazily when `ZhTw` is selected.
const CJK_TC: [(&str, u32); 1] = [("C:/Windows/Fonts/msjh.ttc", 0)];

#[derive(Default)]
struct FontState {
    defs: Option<FontDefinitions>,
    loaded_tc: bool,
}

fn state() -> &'static Mutex<FontState> {
    static STATE: OnceLock<Mutex<FontState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(FontState::default()))
}

/// Convenience helper for SemiBold text at `size`.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// Optional extra CJK font slot loaded lazily for `language`.
pub fn tc_extra_font_for(language: Language) -> Option<&'static str> {
    match language {
        Language::ZhTw => Some("cjk-tc"),
        Language::Vi | Language::En | Language::ZhCn => None,
    }
}

/// Install Latin Regular + SemiBold + Monospace + base CJK fallback fonts.
/// If `initial_lang` is `ZhTw`, also attaches `msjh.ttc` immediately.
pub fn install(ctx: &egui::Context, initial_lang: Language) {
    let mut defs = FontDefinitions::default();

    let regular_key = load_first(&mut defs, "ui-latin", &LATIN_REGULAR);
    if let Some(ref key) = regular_key {
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, key.clone());
    }

    if let Some(mono_key) = load_first(&mut defs, "ui-mono", &MONOSPACE_CANDIDATES) {
        defs.families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, mono_key);
    }
    if let Some(ref key) = regular_key {
        defs.families
            .entry(FontFamily::Monospace)
            .or_default()
            .push(key.clone());
    }

    let semibold_key = load_first(&mut defs, "ui-semibold", &LATIN_SEMIBOLD);
    let prop_fallbacks: Vec<String> = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let semibold_family = defs
        .families
        .entry(FontFamily::Name(SEMIBOLD.into()))
        .or_default();
    if let Some(key) = semibold_key {
        semibold_family.push(key);
    }
    if let Some(ref key) = regular_key {
        semibold_family.push(key.clone());
    }
    for fallback in prop_fallbacks {
        if !semibold_family.contains(&fallback) {
            semibold_family.push(fallback);
        }
    }

    // Load a single compact CJK fallback so `简体中文` / `繁體中文` labels and
    // Chinese employee names render cleanly right on first launch.
    if let Some(cjk_key) = load_first_indexed(&mut defs, "cjk-sc", &CJK_BASE) {
        for family in [
            FontFamily::Proportional,
            FontFamily::Monospace,
            FontFamily::Name(SEMIBOLD.into()),
        ] {
            defs.families
                .entry(family)
                .or_default()
                .push(cjk_key.clone());
        }
    }

    let mut guard = state().lock().unwrap_or_else(|err| err.into_inner());
    guard.loaded_tc = false;
    if tc_extra_font_for(initial_lang).is_some() {
        attach_tc_if_needed(&mut defs, &mut guard);
    }
    guard.defs = Some(defs.clone());
    drop(guard);

    ctx.set_fonts(defs);
}

/// Lazily attach the Taiwan-preferred Traditional Chinese font (`msjh.ttc`)
/// ahead of `cjk-sc` when switching to `ZhTw`.
pub fn ensure_language(ctx: &egui::Context, language: Language) {
    if tc_extra_font_for(language).is_none() {
        return;
    }
    let updated = {
        let mut guard = state().lock().unwrap_or_else(|err| err.into_inner());
        let Some(mut defs) = guard.defs.clone() else {
            return;
        };
        if attach_tc_if_needed(&mut defs, &mut guard) {
            guard.defs = Some(defs.clone());
            Some(defs)
        } else {
            None
        }
    };
    if let Some(defs) = updated {
        ctx.set_fonts(defs);
    }
}

fn attach_tc_if_needed(defs: &mut FontDefinitions, state: &mut FontState) -> bool {
    if state.loaded_tc {
        return false;
    }
    state.loaded_tc = true;
    let Some(key) = load_first_indexed(defs, "cjk-tc", &CJK_TC) else {
        return false;
    };
    for family in [
        FontFamily::Proportional,
        FontFamily::Monospace,
        FontFamily::Name(SEMIBOLD.into()),
    ] {
        let list = defs.families.entry(family).or_default();
        if let Some(pos) = list.iter().position(|item| item == "cjk-sc") {
            list.insert(pos, key.clone());
        } else {
            list.push(key.clone());
        }
    }
    true
}

fn load_first_indexed(
    defs: &mut FontDefinitions,
    key: &str,
    candidates: &[(&str, u32)],
) -> Option<String> {
    for &(path, index) in candidates {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        defs.font_data.insert(key.to_string(), Arc::new(data));
        return Some(key.to_string());
    }
    None
}

fn load_first(defs: &mut FontDefinitions, key: &str, paths: &[&str]) -> Option<String> {
    for path in paths {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        defs.font_data
            .insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
        return Some(key.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tc_extra_font_only_lazy_loaded_for_traditional_chinese() {
        assert_eq!(tc_extra_font_for(Language::Vi), None);
        assert_eq!(tc_extra_font_for(Language::En), None);
        assert_eq!(tc_extra_font_for(Language::ZhCn), None);
        assert_eq!(tc_extra_font_for(Language::ZhTw), Some("cjk-tc"));
    }
}
