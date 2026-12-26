//! Theme (light/dark/system) and the Ant Design color palette mirroring
//! the web dashboard (`web/src/styles.css`).

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle};
use zk_core::ThemeMode;

/// Brand primary (modern slate blue).
pub const PRIMARY: Color32 = Color32::from_rgb(37, 99, 235);
/// Lighter hover tint for primary controls.
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(59, 130, 246);
/// Success green.
pub const SUCCESS: Color32 = Color32::from_rgb(22, 163, 74);
/// Warning amber.
pub const WARNING: Color32 = Color32::from_rgb(245, 158, 11);
/// Error red.
pub const DANGER: Color32 = Color32::from_rgb(239, 68, 68);
/// Lighter hover tint for danger controls.
pub const DANGER_HOVER: Color32 = Color32::from_rgb(248, 113, 113);
/// Purple accent for employee stat cards.
pub const PURPLE: Color32 = Color32::from_rgb(124, 58, 237);
/// Cyan accent for month stat cards and brand highlight.
pub const CYAN: Color32 = Color32::from_rgb(6, 182, 212);
/// Sidebar background (refined deep slate on both themes).
pub const SIDER_BG: Color32 = Color32::from_rgb(11, 14, 20);
/// Sidebar hairline border/divider.
pub const SIDER_BORDER: Color32 = Color32::from_rgb(28, 34, 48);
/// Sidebar item hover fill.
pub const SIDER_HOVER: Color32 = Color32::from_rgb(22, 28, 41);
/// Sidebar bottom user-card surface.
pub const SIDER_FOOTER_BG: Color32 = Color32::from_rgb(15, 19, 28);
/// Sidebar primary text.
pub const SIDER_TEXT: Color32 = Color32::from_rgb(203, 213, 225);
/// Sidebar muted caption/section text.
pub const SIDER_MUTED: Color32 = Color32::from_rgb(130, 144, 166);

/// Strict 4-step typographic scale (+ KPI figure) sized for comfortable desktop reading.
pub const FONT_XS: f32 = 13.5;
pub const FONT_SM: f32 = 15.0;
pub const FONT_MD: f32 = 17.0;
pub const FONT_LG: f32 = 22.0;
pub const FONT_KPI: f32 = 28.0;

/// Apply theme preference, text styles and widget visuals to the context.
pub fn apply(ctx: &egui::Context, theme: ThemeMode) {
    ctx.set_theme(match theme {
        ThemeMode::Dark => egui::ThemePreference::Dark,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::System => egui::ThemePreference::System,
    });

    for kind in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(kind, |style| {
            style.text_styles = [
                (TextStyle::Heading, crate::fonts::semibold(FONT_LG)),
                (
                    TextStyle::Body,
                    FontId::new(FONT_SM, FontFamily::Proportional),
                ),
                (
                    TextStyle::Button,
                    FontId::new(FONT_SM, FontFamily::Proportional),
                ),
                (
                    TextStyle::Small,
                    FontId::new(FONT_XS, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(FONT_SM, FontFamily::Monospace),
                ),
            ]
            .into();
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(10.0, 6.0);
            // Keep global interact_size compact so pills/badges/chips never inflate;
            // toolbar/form controls explicitly opt into widgets::CONTROL_H.
            style.spacing.interact_size = egui::vec2(32.0, 22.0);
            style.spacing.combo_height = 280.0;
            style.spacing.menu_margin = egui::Margin::same(6);
            style.spacing.window_margin = egui::Margin::same(16);
            style.spacing.scroll = egui::style::ScrollStyle::floating();
            style.visuals = visuals(kind == egui::Theme::Dark);
        });
    }
}

fn visuals(dark: bool) -> egui::Visuals {
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let card = card_bg_dark(dark);
    let input = if dark {
        Color32::from_rgb(16, 19, 27)
    } else {
        Color32::from_rgb(255, 255, 255)
    };
    let border = input_border_dark(dark);
    let text = if dark {
        Color32::from_rgb(236, 240, 247)
    } else {
        Color32::from_rgb(15, 23, 42)
    };

    v.dark_mode = dark;
    // Balanced gamma in light mode keeps anti-aliased Segoe UI strokes crisp
    // and solid without the washed-out look of linear or bloated feel of 0.65.
    v.text_alpha_from_coverage = if dark {
        egui::epaint::AlphaFromCoverage::DARK_MODE_DEFAULT
    } else {
        egui::epaint::AlphaFromCoverage::Gamma(0.84)
    };
    v.override_text_color = Some(text);
    v.panel_fill = card;
    v.window_fill = card;
    v.extreme_bg_color = input;
    v.faint_bg_color = if dark {
        Color32::from_rgb(26, 31, 43)
    } else {
        Color32::from_rgb(250, 251, 253)
    };
    v.code_bg_color = if dark {
        Color32::from_rgb(31, 37, 51)
    } else {
        Color32::from_rgb(241, 245, 249)
    };
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(37, 99, 235, 76);
    v.selection.stroke = Stroke::new(1.5_f32, PRIMARY);
    v.hyperlink_color = PRIMARY;
    v.window_stroke = Stroke::new(1.0_f32, border_dark(dark));
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(10);
    v.popup_shadow = popup_shadow(dark);
    v.window_shadow = popup_shadow(dark);

    v.widgets.noninteractive.bg_fill = card;
    v.widgets.noninteractive.weak_bg_fill = card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border_dark(dark));
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, text);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    v.widgets.inactive.bg_fill = input;
    v.widgets.inactive.weak_bg_fill = if dark {
        Color32::from_rgb(28, 33, 45)
    } else {
        Color32::from_rgb(255, 255, 255)
    };
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, text);
    v.widgets.inactive.corner_radius = CornerRadius::same(8);

    v.widgets.hovered.bg_fill = if dark {
        Color32::from_rgb(34, 41, 56)
    } else {
        Color32::from_rgb(244, 248, 255)
    };
    v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, PRIMARY_HOVER);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, text);
    v.widgets.hovered.corner_radius = CornerRadius::same(8);

    v.widgets.active.bg_fill = if dark {
        Color32::from_rgb(26, 54, 102)
    } else {
        Color32::from_rgb(219, 234, 254)
    };
    v.widgets.active.weak_bg_fill = v.widgets.active.bg_fill;
    v.widgets.active.bg_stroke = Stroke::new(1.2_f32, PRIMARY);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, text);
    v.widgets.active.corner_radius = CornerRadius::same(8);

    v.widgets.open.bg_fill = v.widgets.hovered.bg_fill;
    v.widgets.open.weak_bg_fill = v.widgets.hovered.bg_fill;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, PRIMARY);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, text);
    v.widgets.open.corner_radius = CornerRadius::same(8);

    v
}

/// Page background for a dark/light preference.
pub fn page_bg_dark(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(15, 17, 23)
    } else {
        Color32::from_rgb(248, 250, 252)
    }
}

/// Card/panel background for a dark/light preference.
pub fn card_bg_dark(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(22, 26, 35)
    } else {
        Color32::from_rgb(255, 255, 255)
    }
}

/// Subtle structural border color (cards, dividers, headers).
pub fn border_dark(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(37, 43, 59)
    } else {
        Color32::from_rgb(226, 232, 240)
    }
}

/// Slightly crisper border for form inputs and outline buttons.
pub fn input_border_dark(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(50, 58, 79)
    } else {
        Color32::from_rgb(203, 213, 225)
    }
}

/// Secondary text color for a dark/light preference.
pub fn muted_dark(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(156, 169, 190)
    } else {
        Color32::from_rgb(71, 85, 105)
    }
}

/// Calm secondary ink for form labels and table headers.
pub fn label_color(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(180, 192, 210)
    } else {
        Color32::from_rgb(51, 65, 85)
    }
}

/// Subtle card shadow in light mode, flat in dark mode.
pub fn card_shadow(dark: bool) -> Shadow {
    if dark {
        Shadow::NONE
    } else {
        Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_black_alpha(12),
        }
    }
}

/// Subtle top-header drop shadow.
pub fn header_shadow(dark: bool) -> Shadow {
    if dark {
        Shadow::NONE
    } else {
        Shadow {
            offset: [0, 1],
            blur: 6,
            spread: 0,
            color: Color32::from_black_alpha(14),
        }
    }
}

/// Elevated popup/drawer/modal shadow.
pub fn popup_shadow(dark: bool) -> Shadow {
    Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 36 }),
    }
}

/// Dimmed backdrop overlay behind modals and slide-over drawers.
pub fn backdrop_color() -> Color32 {
    Color32::from_black_alpha(115)
}

/// Hover highlight tint for interactive rows.
pub fn row_hover_bg(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(30, 38, 54)
    } else {
        Color32::from_rgb(239, 246, 255)
    }
}

/// Card/panel background.
pub fn card_bg(ui: &egui::Ui) -> Color32 {
    card_bg_dark(ui.visuals().dark_mode)
}

/// Border color.
pub fn border(ui: &egui::Ui) -> Color32 {
    border_dark(ui.visuals().dark_mode)
}

/// Secondary text color.
pub fn muted(ui: &egui::Ui) -> Color32 {
    muted_dark(ui.visuals().dark_mode)
}

/// Table header background tint.
pub fn table_head_bg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(27, 32, 44)
    } else {
        Color32::from_rgb(248, 250, 252)
    }
}
