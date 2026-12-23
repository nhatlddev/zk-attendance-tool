//! Theme (light/dark/system), font sizes and color palette used by the UI.

use eframe::egui::{self, Color32, FontFamily, FontId, TextStyle};
use zk_core::{LiveState, LogLevel, RecordSource, ThemeMode};

/// Apply the theme, font sizes and zoom factor to the whole context.
pub fn apply(ctx: &egui::Context, theme: ThemeMode, ui_scale: f32) {
    ctx.set_theme(match theme {
        ThemeMode::Dark => egui::ThemePreference::Dark,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::System => egui::ThemePreference::System,
    });

    // Larger font sizes than the egui default for both themes.
    for kind in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(kind, |style| {
            style.text_styles = [
                (
                    TextStyle::Heading,
                    FontId::new(23.0, FontFamily::Proportional),
                ),
                (TextStyle::Body, FontId::new(16.0, FontFamily::Proportional)),
                (
                    TextStyle::Button,
                    FontId::new(15.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Small,
                    FontId::new(13.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(15.0, FontFamily::Monospace),
                ),
            ]
            .into();
            style.spacing.item_spacing = egui::vec2(8.0, 7.0);
            style.spacing.button_padding = egui::vec2(9.0, 4.0);
            style.spacing.interact_size.y = 26.0;
        });
    }

    ctx.set_zoom_factor(ui_scale.clamp(0.8, 1.6));
}

/// Color by log level.
pub fn log_level_color(level: LogLevel) -> Color32 {
    match level {
        LogLevel::Trace => Color32::from_rgb(145, 145, 150),
        LogLevel::Info => Color32::from_rgb(110, 180, 250),
        LogLevel::Warn => Color32::from_rgb(235, 185, 80),
        LogLevel::Error => Color32::from_rgb(250, 105, 105),
    }
}

/// Color by trace session state.
pub fn live_state_color(state: LiveState) -> Color32 {
    match state {
        LiveState::Connecting => Color32::from_rgb(235, 185, 80),
        LiveState::Active => Color32::from_rgb(80, 210, 130),
        LiveState::Reconnecting => Color32::from_rgb(240, 150, 70),
        LiveState::Stopped => Color32::from_rgb(150, 150, 150),
    }
}

/// Color by data source.
pub fn source_color(source: RecordSource) -> Color32 {
    match source {
        RecordSource::Live => Color32::from_rgb(80, 210, 130),
        RecordSource::History => Color32::from_rgb(150, 170, 200),
    }
}

/// Color of the device online/offline status dot.
pub fn online_color(online: bool) -> Color32 {
    if online {
        Color32::from_rgb(80, 210, 130)
    } else {
        Color32::from_rgb(150, 150, 150)
    }
}

/// Accent color for a realtime punch.
pub fn punch_accent() -> Color32 {
    Color32::from_rgb(80, 210, 130)
}
