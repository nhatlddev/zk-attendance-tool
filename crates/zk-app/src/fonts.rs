//! Load system fonts: Latin/Vietnamese (Segoe UI) + CJK glyphs (YaHei/JhengHei/SimSun).

use std::sync::Arc;

use eframe::egui;

/// Font for Latin + Vietnamese text (highest priority).
const LATIN_CANDIDATES: [&str; 4] = [
    "C:/Windows/Fonts/segoeui.ttf",
    "C:/Windows/Fonts/tahoma.ttf",
    "C:/Windows/Fonts/arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

/// Fallback fonts for CJK text (simplified + traditional), appended to the end of the fallback chain.
const CJK_CANDIDATES: [(&str, &str, u32); 4] = [
    ("cjk-sc", "C:/Windows/Fonts/msyh.ttc", 0),
    ("cjk-tc", "C:/Windows/Fonts/msjh.ttc", 0),
    ("cjk-ext", "C:/Windows/Fonts/simsunb.ttf", 0),
    (
        "cjk-linux",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        0,
    ),
];

/// Install the fonts into the egui context.
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    if let Some(name) = load_first(&mut fonts, "ui-latin", &LATIN_CANDIDATES) {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, name.clone());
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push(name);
    }

    for (key, path, index) in CJK_CANDIDATES {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut data = egui::FontData::from_owned(bytes);
        data.index = index;
        fonts.font_data.insert(key.to_string(), Arc::new(data));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push(key.to_string());
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push(key.to_string());
    }

    ctx.set_fonts(fonts);
}

fn load_first(
    fonts: &mut egui::FontDefinitions,
    key: &str,
    paths: &[&str],
) -> Option<String> {
    for path in paths {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        fonts.font_data.insert(
            key.to_string(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        return Some(key.to_string());
    }
    None
}
