//! Ant Design-inspired reusable UI components: headers, cards, stat tiles,
//! buttons, underline tabs, pill switches, badges, table helpers, empty
//! states, code pills, date/month pickers and paging.

use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Sense, Stroke};
use zk_api::application::daily::{DailyStatus, ShiftCode};
use zk_store::{DeviceStatus, Role};

use super::icons::{self, Icon};
use crate::fonts;
use crate::i18n::Bundle;
use crate::theme;

const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

/// Standard control height shared across inputs, combos, pickers and buttons.
pub const CONTROL_H: f32 = 38.0;

/// Table row height based on the current font size with comfortable padding.
pub fn row_height(ui: &egui::Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Body) + 22.0).max(44.0)
}

/// Height of a table header row.
pub fn header_height(ui: &egui::Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Body) + 20.0).max(42.0)
}

/// Inline form/toolbar label vertically centered against [`CONTROL_H`].
pub fn form_label(ui: &mut egui::Ui, text: &str) {
    let font_id = egui::FontId::new(theme::FONT_SM, egui::FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_id, Color32::PLACEHOLDER);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(galley.size().x, CONTROL_H), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().galley(
            egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
            galley,
            theme::label_color(ui),
        );
    }
}

/// Stacked label placed directly above a full-width form field.
pub fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(theme::FONT_SM)
            .color(theme::label_color(ui)),
    );
}

/// Spacious single-line text input aligned to [`CONTROL_H`].
pub fn text_input(ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .margin(Margin::symmetric(11, 8))
            .vertical_align(egui::Align::Center)
            .min_size(egui::vec2(0.0, CONTROL_H))
            .desired_width(width),
    )
}

/// Spacious masked password input aligned to [`CONTROL_H`].
pub fn password_input(
    ui: &mut egui::Ui,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .password(true)
            .margin(Margin::symmetric(11, 8))
            .vertical_align(egui::Align::Center)
            .min_size(egui::vec2(0.0, CONTROL_H))
            .desired_width(width),
    )
}

/// Spacious monospace single-line input aligned to [`CONTROL_H`].
pub fn monospace_input(ui: &mut egui::Ui, value: &mut String, width: f32) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .font(egui::TextStyle::Monospace)
            .margin(Margin::symmetric(11, 8))
            .vertical_align(egui::Align::Center)
            .min_size(egui::vec2(0.0, CONTROL_H))
            .desired_width(width),
    )
}

/// Dropdown box uniformly sized to [`CONTROL_H`] so toolbars align cleanly.
pub fn combo_box<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    width: f32,
    selected_text: impl Into<egui::WidgetText>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = CONTROL_H;
        ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
        egui::ComboBox::from_id_salt(id_salt)
            .width(width)
            .selected_text(selected_text)
            .show_ui(ui, add_contents);
    });
}

/// Brand mark tile matching `.brand-mark` in `web/src/styles.css`.
pub fn brand_mark(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = (size * 0.28).round().max(4.0) as u8;
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(radius), theme::PRIMARY);
        // Subtle cyan glow on the lower-right quadrant to echo the web gradient.
        let glow_rect = egui::Rect::from_min_max(
            egui::pos2(rect.left() + size * 0.36, rect.top() + size * 0.36),
            rect.max,
        );
        painter.rect_filled(
            glow_rect,
            CornerRadius::same(radius),
            theme::CYAN.gamma_multiply(0.55),
        );
        let icon_rect = rect.shrink(size * 0.22);
        icons::paint(painter, icon_rect, Icon::Clock, Color32::WHITE);
    }
    response
}

/// Circular user avatar matching `.user-avatar` in `web/src/styles.css`.
pub fn user_avatar(ui: &mut egui::Ui, name: &str, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let center = rect.center();
        let radius = size * 0.5;
        painter.circle_filled(center, radius, theme::PRIMARY);
        painter.circle_stroke(
            center,
            radius - 0.5,
            Stroke::new(1.5_f32, theme::CYAN.gamma_multiply(0.75)),
        );
        let initial = name
            .trim()
            .chars()
            .next()
            .map(|ch| ch.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| "U".to_string());
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            initial,
            fonts::semibold((size * 0.45).max(11.0)),
            Color32::WHITE,
        );
    }
    response
}

/// Rounded card surface with a subtle border and soft light-mode elevation.
pub fn card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let dark = ui.visuals().dark_mode;
    egui::Frame::new()
        .fill(theme::card_bg(ui))
        .stroke(Stroke::new(1.0_f32, theme::border(ui)))
        .corner_radius(CornerRadius::same(12))
        .shadow(theme::card_shadow(dark))
        .inner_margin(Margin::same(18))
        .show(ui, add_contents);
}

/// Card with a bold title (and optional leading icon) on top.
pub fn titled_card_with_icon(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            if let Some(icon) = icon {
                icons::draw(ui, 16.0, icon, theme::PRIMARY);
            }
            ui.label(RichText::new(title).font(fonts::semibold(theme::FONT_MD)));
        });
        ui.add_space(6.0);
        add_contents(ui);
    });
}

/// Card with a bold title on top.
#[allow(dead_code)]
pub fn titled_card(ui: &mut egui::Ui, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    titled_card_with_icon(ui, None, title, add_contents);
}

/// Page header with icon tile, SemiBold title, muted subtitle and actions.
pub fn page_header_with_icon(
    ui: &mut egui::Ui,
    icon: Icon,
    title: &str,
    subtitle: &str,
    actions: impl FnOnce(&mut egui::Ui),
) {
    ui.set_min_width(ui.available_width());
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), Sense::hover());
        if ui.is_rect_visible(rect) {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(10),
                theme::PRIMARY.gamma_multiply(0.11),
            );
            icons::paint(ui.painter(), rect.shrink(10.0), icon, theme::PRIMARY);
        }
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).font(fonts::semibold(theme::FONT_LG)));
            if !subtitle.is_empty() {
                ui.label(
                    RichText::new(subtitle)
                        .color(theme::muted(ui))
                        .size(theme::FONT_SM),
                );
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            actions(ui);
        });
    });
    ui.add_space(12.0);
}

/// Styled primary filled button (Ant Design `type="primary"`).
pub fn primary_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    enabled: bool,
) -> egui::Response {
    styled_button(
        ui,
        icon,
        label,
        enabled,
        ButtonKind::Primary,
        CONTROL_H,
        None,
    )
}

/// Full-width primary button (used in login/setup forms).
pub fn primary_button_wide(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    enabled: bool,
    min_width: f32,
    height: f32,
) -> egui::Response {
    styled_button(
        ui,
        icon,
        label,
        enabled,
        ButtonKind::Primary,
        height,
        Some(min_width),
    )
}

/// Styled outline/default button (Ant Design default button).
pub fn default_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    enabled: bool,
) -> egui::Response {
    styled_button(
        ui,
        icon,
        label,
        enabled,
        ButtonKind::Default,
        CONTROL_H,
        None,
    )
}

/// Styled danger filled button (confirm delete / stop trace / restore).
pub fn danger_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    enabled: bool,
) -> egui::Response {
    styled_button(
        ui,
        icon,
        label,
        enabled,
        ButtonKind::Danger,
        CONTROL_H,
        None,
    )
}

/// Compact table/inline button with optional icon.
pub fn small_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    enabled: bool,
) -> egui::Response {
    styled_button(ui, icon, label, enabled, ButtonKind::Default, 30.0, None)
}

/// Compact red-outlined button for destructive table actions (delete / revoke).
pub fn danger_small_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    styled_button(
        ui,
        Some(Icon::Trash),
        label,
        enabled,
        ButtonKind::DangerOutline,
        30.0,
        None,
    )
}

/// Borderless icon-only square button (sidebar collapse, drawer close, etc.).
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> egui::Response {
    let size = egui::vec2(CONTROL_H, CONTROL_H);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let dark = ui.visuals().dark_mode;
        let hover_t = ui.ctx().animate_bool_responsive(
            response.id,
            response.hovered() || response.is_pointer_button_down_on(),
        );
        if hover_t > 0.01 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(7),
                theme::row_hover_bg(dark).gamma_multiply(hover_t),
            );
        }
        let color = lerp_color(ui.visuals().text_color(), theme::PRIMARY, hover_t);
        icons::paint(ui.painter(), rect.shrink(8.5), icon, color);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

#[derive(Clone, Copy)]
enum ButtonKind {
    Primary,
    Default,
    Danger,
    DangerOutline,
}

fn styled_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    enabled: bool,
    kind: ButtonKind,
    height: f32,
    min_width: Option<f32>,
) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let small = height <= 31.0;
    let font_id = if small {
        egui::FontId::new(theme::FONT_XS, egui::FontFamily::Proportional)
    } else {
        egui::FontId::new(theme::FONT_SM, egui::FontFamily::Proportional)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, Color32::PLACEHOLDER);
    let icon_w = if icon.is_some() {
        if small {
            13.0
        } else {
            14.0
        }
    } else {
        0.0
    };
    let gap = if icon.is_some() && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    let pad_x = if small { 10.0 } else { 14.0 };
    let content_w = icon_w + gap + galley.size().x;
    let total_w = (content_w + pad_x * 2.0).max(min_width.unwrap_or(0.0));

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(total_w, height), sense);
    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_responsive(response.id, enabled && response.hovered());
        let (fill, stroke, fg) = if !enabled {
            (
                if dark {
                    Color32::from_rgb(30, 35, 48)
                } else {
                    Color32::from_rgb(241, 245, 249)
                },
                Stroke::new(1.0_f32, theme::border_dark(dark)),
                theme::muted_dark(dark).gamma_multiply(0.8),
            )
        } else {
            match kind {
                ButtonKind::Primary => (
                    lerp_color(theme::PRIMARY, theme::PRIMARY_HOVER, hover_t),
                    Stroke::NONE,
                    Color32::WHITE,
                ),
                ButtonKind::Danger => (
                    lerp_color(theme::DANGER, theme::DANGER_HOVER, hover_t),
                    Stroke::NONE,
                    Color32::WHITE,
                ),
                ButtonKind::DangerOutline => (
                    lerp_color(
                        Color32::TRANSPARENT,
                        theme::DANGER.gamma_multiply(0.08),
                        hover_t,
                    ),
                    Stroke::new(
                        1.0_f32,
                        lerp_color(theme::DANGER.gamma_multiply(0.45), theme::DANGER, hover_t),
                    ),
                    theme::DANGER,
                ),
                ButtonKind::Default => {
                    let base_bg = theme::card_bg_dark(dark);
                    let hover_bg = if dark {
                        Color32::from_rgb(32, 39, 54)
                    } else {
                        Color32::from_rgb(244, 248, 255)
                    };
                    (
                        lerp_color(base_bg, hover_bg, hover_t),
                        Stroke::new(
                            1.0_f32,
                            lerp_color(
                                theme::input_border_dark(dark),
                                theme::PRIMARY_HOVER,
                                hover_t,
                            ),
                        ),
                        lerp_color(ui.visuals().text_color(), theme::PRIMARY, hover_t),
                    )
                }
            }
        };
        let radius = CornerRadius::same(if small { 6 } else { 7 });
        let painter = ui.painter();
        painter.rect_filled(rect, radius, fill);
        if stroke != Stroke::NONE {
            painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
        }
        let mut cursor_x = rect.center().x - content_w * 0.5;
        if let Some(icon) = icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(cursor_x + icon_w * 0.5, rect.center().y),
                egui::vec2(icon_w, icon_w),
            );
            icons::paint(painter, icon_rect, icon, fg);
            cursor_x += icon_w + gap;
        }
        painter.galley(
            egui::pos2(cursor_x, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Ant Design-style pill toggle switch (`44×24`). Returns `true` when clicked.
pub fn toggle_switch(ui: &mut egui::Ui, on: bool, enabled: bool) -> egui::Response {
    let size = egui::vec2(44.0, 24.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, on);
        let dark = ui.visuals().dark_mode;
        let off_fill = if dark {
            Color32::from_rgb(70, 76, 86)
        } else {
            Color32::from_rgb(191, 197, 206)
        };
        let on_fill = theme::SUCCESS;
        let mut fill = lerp_color(off_fill, on_fill, how_on);
        if !enabled {
            fill = fill.gamma_multiply(0.5);
        }
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(12), fill);
        let knob_r = 9.0;
        let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), how_on);
        let center = egui::pos2(x, rect.center().y);
        painter.circle_filled(
            center + egui::vec2(0.0, 1.0),
            knob_r,
            Color32::from_black_alpha(35),
        );
        painter.circle_filled(center, knob_r, Color32::WHITE);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Horizontal underline tabs matching Ant Design `Tabs`. Returns `true` when
/// the active tab changed.
pub fn underline_tabs<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    current: &mut T,
    items: &[(T, Icon, &str)],
) -> bool {
    let mut changed = false;
    let border_color = theme::border(ui);
    let full_width = ui.available_width();
    let start_pos = ui.cursor().min;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 22.0;
        for &(value, icon, label) in items {
            let active = *current == value;
            let font_id = if active {
                fonts::semibold(theme::FONT_SM)
            } else {
                egui::FontId::new(theme::FONT_SM, egui::FontFamily::Proportional)
            };
            let galley =
                ui.painter()
                    .layout_no_wrap(label.to_string(), font_id, Color32::PLACEHOLDER);
            let width = 15.0 + 7.0 + galley.size().x + 4.0;
            let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 38.0), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if ui.is_rect_visible(rect) {
                let color = if active {
                    theme::PRIMARY
                } else if response.hovered() {
                    theme::PRIMARY_HOVER
                } else {
                    theme::muted(ui)
                };
                let icon_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 8.5, rect.center().y),
                    egui::vec2(15.0, 15.0),
                );
                icons::paint(ui.painter(), icon_rect, icon, color);
                ui.painter().galley(
                    egui::pos2(rect.left() + 22.0, rect.center().y - galley.size().y * 0.5),
                    galley,
                    color,
                );
                if active {
                    let bar = egui::Rect::from_min_max(
                        egui::pos2(rect.left(), rect.bottom() - 2.5),
                        egui::pos2(rect.right(), rect.bottom()),
                    );
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(1), theme::PRIMARY);
                }
            }
            if response.clicked() && !active {
                *current = value;
                changed = true;
            }
        }
    });

    // Subtle full-width hairline below tabs.
    let y = start_pos.y + 38.0;
    ui.painter().line_segment(
        [
            egui::pos2(start_pos.x, y),
            egui::pos2(start_pos.x + full_width, y),
        ],
        Stroke::new(1.0_f32, border_color),
    );
    ui.add_space(10.0);
    changed
}

/// Styled table header cell with continuous header band fill and bottom divider.
pub fn table_header(ui: &mut egui::Ui, label: &str) {
    let gap = ui.spacing().item_spacing.x * 0.5 + 1.0;
    let rect = ui.max_rect().expand2(egui::vec2(gap, 0.0));
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, theme::table_head_bg(ui));
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0_f32, theme::border(ui)),
    );
    ui.add_space(8.0);
    ui.label(
        RichText::new(label)
            .font(fonts::semibold(theme::FONT_XS))
            .color(theme::label_color(ui)),
    );
}

/// Centered empty state with inbox icon and muted label.
pub fn empty_state(ui: &mut egui::Ui, text: &str) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        icons::draw(ui, 34.0, Icon::Inbox, theme::muted(ui).gamma_multiply(0.55));
        ui.add_space(6.0);
        ui.label(
            RichText::new(text)
                .color(theme::muted(ui))
                .size(theme::FONT_SM),
        );
    });
    ui.add_space(18.0);
}

/// Compact painted monospace code pill (`27px` tall) for IDs and `ip:port`.
pub fn code_pill(ui: &mut egui::Ui, text: &str) {
    let dark = ui.visuals().dark_mode;
    let font_id = egui::FontId::new(theme::FONT_XS, egui::FontFamily::Monospace);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_id, Color32::PLACEHOLDER);
    let height = 27.0_f32;
    let pad_x = 7.0_f32;
    let width = galley.size().x + pad_x * 2.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let stroke_col = if dark {
            theme::border_dark(true)
        } else {
            Color32::from_rgb(226, 232, 240)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(5), ui.visuals().code_bg_color);
        painter.rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, stroke_col),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            egui::pos2(rect.left() + pad_x, rect.center().y - galley.size().y * 0.5),
            galley,
            ui.visuals().text_color(),
        );
    }
}

/// Horizontal scroll wrapper with a clean 1px rounded frame for tables.
/// Clamps viewport width to `available_width` so wide tables scroll internally
/// without pushing page headers or side cards off the right edge.
pub fn table_scroll(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    min_width: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let avail_w = (ui.available_width() - 2.0).max(200.0);
    let table_w = avail_w.max(min_width);
    egui::Frame::new()
        .fill(theme::card_bg(ui))
        .stroke(Stroke::new(1.0_f32, theme::border(ui)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(id_salt)
                .max_width(avail_w)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_min_width(table_w);
                    ui.set_width(table_w);
                    ui.spacing_mut().item_spacing.x = 12.0;
                    add_contents(ui);
                });
        });
}

/// Colored pill label.
pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    badge_inner(ui, text, color, false);
}

/// Colored pill label with a leading 6px status dot.
pub fn status_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    badge_inner(ui, text, color, true);
}

fn badge_inner(ui: &mut egui::Ui, text: &str, color: Color32, with_dot: bool) {
    let font_id = egui::FontId::new(theme::FONT_XS, egui::FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_id, Color32::PLACEHOLDER);
    let dot_space = if with_dot { 11.0_f32 } else { 0.0 };
    let pad_x = 10.0_f32;
    let height = 25.0_f32;
    let width = pad_x * 2.0 + dot_space + galley.size().x;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(12), color.gamma_multiply(0.11));
        painter.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, color.gamma_multiply(0.28)),
            egui::StrokeKind::Inside,
        );
        let mut x = rect.left() + pad_x;
        if with_dot {
            painter.circle_filled(egui::pos2(x + 3.0, rect.center().y), 3.0, color);
            x += dot_space;
        }
        painter.galley(
            egui::pos2(x, rect.center().y - galley.size().y * 0.5),
            galley,
            color,
        );
    }
}

/// Stat tile matching `web/src/shared/components/StatCard.tsx`.
#[allow(clippy::too_many_arguments)]
pub fn stat_tile(
    ui: &mut egui::Ui,
    width: f32,
    icon: Icon,
    label: &str,
    value: String,
    sub: &str,
    accent: Color32,
    sub_color: Color32,
) {
    let dark = ui.visuals().dark_mode;
    let total_size = egui::vec2(width, 108.0);
    let (rect, response) = ui.allocate_exact_size(total_size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_responsive(response.id, response.hovered());
        let border_col = lerp_color(
            theme::border_dark(dark),
            accent.gamma_multiply(0.55),
            hover_t,
        );
        let painter = ui.painter();
        let shadow = theme::card_shadow(dark);
        if shadow != egui::Shadow::NONE {
            painter.add(shadow.as_shape(rect, CornerRadius::same(12)));
        }
        painter.rect_filled(rect, CornerRadius::same(12), theme::card_bg_dark(dark));
        painter.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, border_col),
            egui::StrokeKind::Inside,
        );

        let circle_center = egui::pos2(rect.left() + 42.0, rect.center().y);
        painter.circle_filled(circle_center, 24.0, accent.gamma_multiply(0.13));
        icons::paint(
            painter,
            egui::Rect::from_center_size(circle_center, egui::vec2(22.0, 22.0)),
            icon,
            accent,
        );

        let text_x = rect.left() + 80.0;
        let max_text_w = (rect.right() - text_x - 14.0).max(40.0);
        let title_galley = painter.layout(
            label.to_string(),
            egui::FontId::new(theme::FONT_SM, egui::FontFamily::Proportional),
            theme::muted_dark(dark),
            max_text_w,
        );
        let value_galley = painter.layout_no_wrap(value, fonts::semibold(theme::FONT_KPI), accent);
        let sub_galley = painter.layout(
            sub.to_string(),
            egui::FontId::new(theme::FONT_XS, egui::FontFamily::Proportional),
            sub_color,
            max_text_w,
        );
        let block_h =
            title_galley.size().y + 2.0 + value_galley.size().y + 2.0 + sub_galley.size().y;
        let mut y = rect.center().y - block_h * 0.5;
        painter.galley(
            egui::pos2(text_x, y),
            title_galley.clone(),
            theme::muted_dark(dark),
        );
        y += title_galley.size().y + 2.0;
        painter.galley(egui::pos2(text_x, y), value_galley.clone(), accent);
        y += value_galley.size().y + 2.0;
        painter.galley(egui::pos2(text_x, y), sub_galley, sub_color);
    }
}

/// Inline error banner.
pub fn error_banner(ui: &mut egui::Ui, message: &str) {
    notice_banner(ui, message, true);
}

/// Inline info/error notice with leading status icon.
pub fn notice_banner(ui: &mut egui::Ui, message: &str, error: bool) {
    let color = if error { theme::DANGER } else { theme::SUCCESS };
    let icon = if error { Icon::Warning } else { Icon::Check };
    egui::Frame::new()
        .fill(color.gamma_multiply(0.10))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                icons::draw(ui, 15.0, icon, color);
                ui.colored_label(color, message);
            });
        });
}

/// Spinner + label used while a request is in flight.
pub fn loading_row(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(RichText::new(text).color(theme::muted(ui)));
    });
}

/// Pager with range info and prev/next buttons. Returns `true` when the page changed.
pub fn pager(
    ui: &mut egui::Ui,
    page: &mut u32,
    page_size: u32,
    total: i64,
    bundle: Bundle,
    loading: bool,
) -> bool {
    let total = total.max(0) as u64;
    let page_size = u64::from(page_size.max(1));
    let pages = total.div_ceil(page_size).max(1);
    let mut changed = false;
    ui.horizontal(|ui| {
        let from = if total == 0 {
            0
        } else {
            (u64::from((*page).max(1) - 1) * page_size + 1).min(total)
        };
        let to = (u64::from((*page).max(1)) * page_size).min(total);
        let info = bundle.tf(
            "pageInfo",
            &[
                ("from", &from.to_string()),
                ("to", &to.to_string()),
                ("total", &total.to_string()),
            ],
        );
        ui.label(
            RichText::new(info)
                .size(theme::FONT_XS)
                .color(theme::muted(ui)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_button(
                ui,
                Some(Icon::ChevronRight),
                bundle.get("next"),
                !loading && u64::from(*page) < pages,
            )
            .clicked()
            {
                *page += 1;
                changed = true;
            }
            ui.label(
                RichText::new(format!("{} / {}", (*page).max(1), pages))
                    .size(theme::FONT_XS)
                    .color(theme::label_color(ui)),
            );
            if small_button(
                ui,
                Some(Icon::ChevronLeft),
                bundle.get("prev"),
                !loading && *page > 1,
            )
            .clicked()
            {
                *page = (*page - 1).max(1);
                changed = true;
            }
        });
    });
    changed
}

/// Pure-egui calendar date picker bound to a `YYYY-MM-DD` string.
/// Returns `true` if a date was picked from the popup.
pub fn date_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    placeholder: &str,
) -> bool {
    let mut changed = false;
    let open_id = ui.id().with(("dp_open", id_salt));
    let view_id = ui.id().with(("dp_view", id_salt));
    let mut is_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));

    let anchor_resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            text_input(ui, value, placeholder, 124.0);
            let btn = icon_button(ui, Icon::Calendar, placeholder);
            if btn.clicked() {
                is_open = !is_open;
                let today = Local::now().date_naive();
                let seed = parse_ymd(value).unwrap_or(today);
                ui.ctx()
                    .data_mut(|d| d.insert_temp(view_id, (seed.year(), seed.month())));
            }
            btn
        })
        .inner;

    if is_open {
        let today = Local::now().date_naive();
        let (mut year, mut month) = ui
            .ctx()
            .data(|d| d.get_temp::<(i32, u32)>(view_id))
            .unwrap_or_else(|| {
                let d = parse_ymd(value).unwrap_or(today);
                (d.year(), d.month())
            });
        let selected = parse_ymd(value);
        let dark = ui.visuals().dark_mode;

        let popup_pos = egui::pos2(
            anchor_resp.rect.left() - 128.0,
            anchor_resp.rect.bottom() + 4.0,
        );
        let area_resp = egui::Area::new(open_id.with("popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(theme::card_bg_dark(dark))
                    .stroke(Stroke::new(1.0_f32, theme::border_dark(dark)))
                    .corner_radius(CornerRadius::same(10))
                    .shadow(theme::popup_shadow(dark))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(232.0);
                        ui.horizontal(|ui| {
                            if icon_button(ui, Icon::ChevronLeft, "<").clicked() {
                                (year, month) = shift_month(year, month, -1);
                            }
                            ui.with_layout(
                                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("{year:04}-{month:02}"))
                                            .font(fonts::semibold(14.0)),
                                    );
                                },
                            );
                            if icon_button(ui, Icon::ChevronRight, ">").clicked() {
                                (year, month) = shift_month(year, month, 1);
                            }
                        });
                        ui.add_space(6.0);

                        egui::Grid::new(open_id.with("grid"))
                            .spacing([4.0, 4.0])
                            .show(ui, |ui| {
                                for wd in WEEKDAYS {
                                    let (r, _) = ui.allocate_exact_size(
                                        egui::vec2(29.0, 22.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        wd,
                                        egui::FontId::new(11.5, egui::FontFamily::Proportional),
                                        theme::muted_dark(dark),
                                    );
                                }
                                ui.end_row();

                                let offset = first_weekday_offset(year, month);
                                let days = days_in_month(year, month);
                                let mut col = 0u32;
                                for _ in 0..offset {
                                    ui.allocate_exact_size(egui::vec2(29.0, 26.0), Sense::hover());
                                    col += 1;
                                }
                                for day in 1..=days {
                                    let date = NaiveDate::from_ymd_opt(year, month, day);
                                    let is_selected = date.is_some() && date == selected;
                                    let is_today = date == Some(today);
                                    let (r, resp) = ui.allocate_exact_size(
                                        egui::vec2(29.0, 26.0),
                                        Sense::click(),
                                    );
                                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if is_selected {
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(6),
                                            theme::PRIMARY,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(6),
                                            theme::row_hover_bg(dark),
                                        );
                                    }
                                    if is_today && !is_selected {
                                        ui.painter().rect_stroke(
                                            r,
                                            CornerRadius::same(6),
                                            Stroke::new(1.0_f32, theme::PRIMARY),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    let text_col = if is_selected {
                                        Color32::WHITE
                                    } else if is_today {
                                        theme::PRIMARY
                                    } else {
                                        ui.visuals().text_color()
                                    };
                                    ui.painter().text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        day.to_string(),
                                        egui::FontId::new(12.5, egui::FontFamily::Proportional),
                                        text_col,
                                    );
                                    if resp.clicked() {
                                        *value = format!("{year:04}-{month:02}-{day:02}");
                                        changed = true;
                                        is_open = false;
                                    }
                                    col += 1;
                                    if col == 7 {
                                        ui.end_row();
                                        col = 0;
                                    }
                                }
                            });

                        ui.add_space(6.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.link(today.format("%Y-%m-%d").to_string()).clicked() {
                                *value = today.format("%Y-%m-%d").to_string();
                                changed = true;
                                is_open = false;
                            }
                        });
                    });
            });

        ui.ctx().data_mut(|d| d.insert_temp(view_id, (year, month)));
        let escape = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        let clicked_outside = ui.ctx().input(|i| {
            i.pointer.any_pressed()
                && i.pointer.interact_pos().is_some_and(|pos| {
                    !area_resp.response.rect.contains(pos) && !anchor_resp.rect.contains(pos)
                })
        });
        if escape || clicked_outside {
            is_open = false;
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(open_id, is_open));
    changed
}

/// Pure-egui month picker bound to a `YYYY-MM` string.
/// Returns `true` if a month was picked from the popup.
pub fn month_picker(ui: &mut egui::Ui, id_salt: &str, value: &mut String) -> bool {
    let mut changed = false;
    let open_id = ui.id().with(("mp_open", id_salt));
    let view_id = ui.id().with(("mp_view", id_salt));
    let mut is_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));

    let anchor_resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            text_input(ui, value, "YYYY-MM", 106.0);
            let btn = icon_button(ui, Icon::Calendar, "YYYY-MM");
            if btn.clicked() {
                is_open = !is_open;
                let seed_year = parse_ym(value)
                    .map(|(y, _)| y)
                    .unwrap_or_else(|| Local::now().year());
                ui.ctx().data_mut(|d| d.insert_temp(view_id, seed_year));
            }
            btn
        })
        .inner;

    if is_open {
        let mut year = ui
            .ctx()
            .data(|d| d.get_temp::<i32>(view_id))
            .unwrap_or_else(|| Local::now().year());
        let selected = parse_ym(value);
        let dark = ui.visuals().dark_mode;
        let popup_pos = egui::pos2(
            anchor_resp.rect.left() - 110.0,
            anchor_resp.rect.bottom() + 4.0,
        );
        let area_resp = egui::Area::new(open_id.with("popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(theme::card_bg_dark(dark))
                    .stroke(Stroke::new(1.0_f32, theme::border_dark(dark)))
                    .corner_radius(CornerRadius::same(10))
                    .shadow(theme::popup_shadow(dark))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(210.0);
                        ui.horizontal(|ui| {
                            if icon_button(ui, Icon::ChevronLeft, "<").clicked() {
                                year -= 1;
                            }
                            ui.with_layout(
                                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("{year:04}"))
                                            .font(fonts::semibold(14.0)),
                                    );
                                },
                            );
                            if icon_button(ui, Icon::ChevronRight, ">").clicked() {
                                year += 1;
                            }
                        });
                        ui.add_space(8.0);
                        egui::Grid::new(open_id.with("grid"))
                            .spacing([6.0, 6.0])
                            .show(ui, |ui| {
                                for m in 1..=12u32 {
                                    let is_selected = selected == Some((year, m));
                                    let (r, resp) = ui.allocate_exact_size(
                                        egui::vec2(64.0, 30.0),
                                        Sense::click(),
                                    );
                                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if is_selected {
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(6),
                                            theme::PRIMARY,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(6),
                                            theme::row_hover_bg(dark),
                                        );
                                    }
                                    let text_col = if is_selected {
                                        Color32::WHITE
                                    } else {
                                        ui.visuals().text_color()
                                    };
                                    ui.painter().text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        format!("{m:02}"),
                                        fonts::semibold(13.0),
                                        text_col,
                                    );
                                    if resp.clicked() {
                                        *value = format!("{year:04}-{m:02}");
                                        changed = true;
                                        is_open = false;
                                    }
                                    if m % 3 == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
            });
        ui.ctx().data_mut(|d| d.insert_temp(view_id, year));
        let escape = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        let clicked_outside = ui.ctx().input(|i| {
            i.pointer.any_pressed()
                && i.pointer.interact_pos().is_some_and(|pos| {
                    !area_resp.response.rect.contains(pos) && !anchor_resp.rect.contains(pos)
                })
        });
        if escape || clicked_outside {
            is_open = false;
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(open_id, is_open));
    changed
}

/// Parse a `YYYY-MM-DD` string.
pub fn parse_ymd(raw: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").ok()
}

/// Parse a `YYYY-MM` string.
pub fn parse_ym(raw: &str) -> Option<(i32, u32)> {
    let trimmed = raw.trim();
    let (y, m) = trimmed.split_once('-')?;
    let year = y.parse::<i32>().ok()?;
    let month = m.parse::<u32>().ok()?;
    if (1..=12).contains(&month) {
        Some((year, month))
    } else {
        None
    }
}

/// Number of days in `(year, month)`.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = shift_month(year, month, 1);
    let next = NaiveDate::from_ymd_opt(ny, nm, 1).expect("valid first of month");
    (next - chrono::Duration::days(1)).day()
}

/// Shift `(year, month)` by `delta` months (`-1` or `+1`).
pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let ny = total.div_euclid(12);
    let nm = (total.rem_euclid(12) + 1) as u32;
    (ny, nm)
}

/// Monday-based column index (`0..=6`) for the 1st of `(year, month)`.
pub fn first_weekday_offset(year: i32, month: u32) -> u32 {
    NaiveDate::from_ymd_opt(year, month, 1)
        .map(|d| d.weekday().num_days_from_monday())
        .unwrap_or(0)
}

/// Device reachability pill with status dot.
pub fn device_status_badge(ui: &mut egui::Ui, status: DeviceStatus, bundle: Bundle) {
    let (key, color) = match status {
        DeviceStatus::Online => ("online", theme::SUCCESS),
        DeviceStatus::Offline => ("offline", theme::DANGER),
        DeviceStatus::Unknown => ("unknown", theme::muted(ui)),
    };
    status_badge(ui, bundle.get(key), color);
}

/// Role pill.
pub fn role_badge(ui: &mut egui::Ui, role: Role, bundle: Bundle) {
    if role.is_admin() {
        badge(ui, bundle.get("roleAdmin"), theme::PRIMARY);
    } else {
        badge(ui, bundle.get("roleViewer"), theme::muted(ui));
    }
}

/// Shift code label.
pub fn shift_label(shift: ShiftCode) -> &'static str {
    match shift {
        ShiftCode::Office => "OFFICE",
        ShiftCode::Shift1 => "SHIFT_1",
        ShiftCode::Shift2 => "SHIFT_2",
        ShiftCode::Shift3 => "SHIFT_3",
    }
}

/// Daily status badge with status dot.
pub fn daily_status_badge(ui: &mut egui::Ui, status: DailyStatus, bundle: Bundle) {
    let (key, color) = match status {
        DailyStatus::OnTime => ("statusOnTime", theme::SUCCESS),
        DailyStatus::Late => ("statusLate", theme::WARNING),
        DailyStatus::EarlyLeave => ("statusEarlyLeave", theme::WARNING),
        DailyStatus::LateAndEarly => ("statusLateAndEarly", theme::DANGER),
        DailyStatus::SinglePunch => ("statusSinglePunch", theme::PURPLE),
    };
    status_badge(ui, bundle.get(key), color);
}

/// Source pill (`history` / `live`).
pub fn source_badge(ui: &mut egui::Ui, source: &str) {
    let color = if source == "live" {
        theme::SUCCESS
    } else {
        theme::PRIMARY
    };
    status_badge(ui, source, color);
}

/// Small label + value cell for detail panels.
pub fn field(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(
        RichText::new(label)
            .color(theme::muted(ui))
            .size(theme::FONT_XS),
    );
    ui.label(RichText::new(value).size(theme::FONT_SM));
}

/// Monospace timestamp display (or an em dash when empty).
pub fn dash_if_empty(value: &str) -> String {
    if value.trim().is_empty() {
        "—".to_string()
    } else {
        value.to_string()
    }
}

/// Optional value display.
pub fn optional(value: Option<&str>) -> String {
    value
        .filter(|text| !text.trim().is_empty())
        .unwrap_or("—")
        .to_string()
}

/// Truncate long text for single-line table cells without per-frame heavy work.
pub fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_helpers_handle_leap_years_and_boundaries() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(first_weekday_offset(2026, 12), 1); // 2026-12-01 is Tuesday
        assert_eq!(
            parse_ymd("2026-12-25"),
            NaiveDate::from_ymd_opt(2026, 12, 25)
        );
        assert_eq!(parse_ymd("invalid"), None);
        assert_eq!(parse_ym("2026-12"), Some((2026, 12)));
        assert_eq!(parse_ym("2026-13"), None);
    }
}
