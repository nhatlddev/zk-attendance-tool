//! UI layer: collapsible Ant Design-inspired app shell, navigation,
//! header controls, toast, confirm modal backdrop and page dispatch.

mod admin;
mod attendance;
mod devices;
mod employees;
mod icons;
mod live;
mod login;
mod overview;
mod setup;
mod widgets;

use std::time::Duration;

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Sense, Stroke};
use zk_core::{Language, ThemeMode};

use self::icons::Icon;
use crate::backend::Command;
use crate::fonts;
use crate::i18n;
use crate::state::{AppState, ConfirmAction, Page, Screen};
use crate::theme;

const SIDER_EXPANDED_W: f32 = 244.0;
const SIDER_COLLAPSED_W: f32 = 68.0;

impl eframe::App for AppState {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.on_frame();

        match self.screen {
            Screen::Dashboard => self.dashboard(ctx),
            other => {
                let dark = ctx.style().visuals.dark_mode;
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(theme::page_bg_dark(dark)))
                    .show(ctx, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("screen_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| match other {
                                Screen::Setup => setup::show(self, ui),
                                Screen::Login => login::show(self, ui),
                                Screen::Boot => boot_screen(self, ui),
                                _ => fatal_screen(self, ui),
                            });
                    });
            }
        }

        self.overlays(ctx);
        self.schedule_repaint(ctx);
    }
}

impl AppState {
    fn dashboard(&mut self, ctx: &egui::Context) {
        let dark = ctx.style().visuals.dark_mode;
        let page_bg = theme::page_bg_dark(dark);
        let card_bg = theme::card_bg_dark(dark);
        let border = theme::border_dark(dark);
        let target_w = if self.prefs.sidebar_collapsed {
            SIDER_COLLAPSED_W
        } else {
            SIDER_EXPANDED_W
        };
        let sider_w = ctx.animate_value_with_time(egui::Id::new("app_sider_w"), target_w, 0.16);

        let side_resp = egui::SidePanel::left("app_sidebar")
            .resizable(false)
            .exact_width(sider_w)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDER_BG)
                    .inner_margin(Margin::ZERO),
            )
            .show(ctx, |ui| sidebar(self, ui, sider_w < 150.0));
        let side_rect = side_resp.response.rect;
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("app_sidebar_border"),
        ))
        .line_segment(
            [side_rect.right_top(), side_rect.right_bottom()],
            Stroke::new(1.0_f32, theme::SIDER_BORDER),
        );

        let header_resp = egui::TopBottomPanel::top("app_header")
            .exact_height(60.0)
            .frame(
                egui::Frame::new()
                    .fill(card_bg)
                    .shadow(theme::header_shadow(dark))
                    .inner_margin(Margin::symmetric(18, 10)),
            )
            .show(ctx, |ui| header(self, ui));
        let header_rect = header_resp.response.rect;
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("app_header_border"),
        ))
        .line_segment(
            [header_rect.left_bottom(), header_rect.right_bottom()],
            Stroke::new(1.0_f32, border),
        );

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(page_bg).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                let viewport_w = ui.available_width();
                egui::ScrollArea::vertical()
                    .id_salt(("page_scroll", self.page as u8))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let content_w = (viewport_w - 44.0).max(320.0);
                        egui::Frame::new()
                            .inner_margin(Margin::same(22))
                            .show(ui, |ui| {
                                ui.set_width(content_w);
                                ui.set_max_width(content_w);
                                match self.page {
                                    Page::Overview => overview::show(self, ui),
                                    Page::Devices => devices::show(self, ui),
                                    Page::Live => live::show(self, ui),
                                    Page::Attendance => attendance::show(self, ui),
                                    Page::Employees => employees::show(self, ui),
                                    Page::Admin => admin::show(self, ui),
                                }
                            });
                    });
            });
    }

    /// Toast + confirmation modal drawn above the current screen.
    fn overlays(&mut self, ctx: &egui::Context) {
        if let Some(toast) = &self.toast {
            let color = if toast.error {
                theme::DANGER
            } else {
                theme::SUCCESS
            };
            let icon = if toast.error {
                Icon::Warning
            } else {
                Icon::Check
            };
            let text = toast.text.clone();
            egui::Area::new(egui::Id::new("app_toast"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_BOTTOM, [-20.0, -20.0])
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(color)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(16, 10))
                        .shadow(theme::popup_shadow(true))
                        .show(ui, |ui| {
                            ui.set_max_width(520.0);
                            ui.horizontal(|ui| {
                                icons::draw(ui, 16.0, icon, Color32::WHITE);
                                ui.label(
                                    RichText::new(text)
                                        .font(fonts::semibold(13.5))
                                        .color(Color32::WHITE),
                                );
                            });
                        });
                });
        }
        confirm_dialog(self, ctx);
    }

    /// Poll background work only while something is in flight and stop
    /// repainting entirely when the dashboard is idle.
    fn schedule_repaint(&self, ctx: &egui::Context) {
        if self.job.as_ref().is_some_and(|job| job.state == "running") {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        if let Some(toast) = &self.toast {
            let remaining = Duration::from_secs(4)
                .saturating_sub(toast.at.elapsed())
                .max(Duration::from_millis(60));
            ctx.request_repaint_after(remaining);
        }
        let busy = match self.screen {
            Screen::Boot => false,
            Screen::Setup => self.setup.testing || self.setup.selecting || self.setup.creating,
            Screen::Login => self.login.busy,
            Screen::Dashboard => self.any_loading(),
            Screen::Fatal => false,
        };
        if busy {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn any_loading(&self) -> bool {
        self.overview.loading
            || self.devices.loading
            || self
                .devices
                .details
                .as_ref()
                .is_some_and(|details| details.loading)
            || self.attendance.records_loading
            || self.attendance.monthly_loading
            || self.attendance.daily_loading
            || self.attendance.export_busy
            || self.employees.loading
            || self.admin.users_loading
            || self.admin.users_busy
            || self.admin.keys_loading
            || self.admin.keys_busy
            || self.admin.system_loading
            || self.admin.audit_loading
            || self.admin.backup_busy
            || self.admin.restore_busy
            || self.auto_live_busy
    }
}

fn page_icon(page: Page) -> Icon {
    match page {
        Page::Overview => Icon::Dashboard,
        Page::Devices => Icon::Desktop,
        Page::Live => Icon::Bolt,
        Page::Attendance => Icon::Calendar,
        Page::Employees => Icon::Users,
        Page::Admin => Icon::Settings,
    }
}

fn sidebar(app: &mut AppState, ui: &mut egui::Ui, collapsed: bool) {
    let s = app.bundle;
    let actor = app
        .session
        .as_ref()
        .map(|session| session.principal.actor.clone())
        .unwrap_or_default();
    let role_key = if app.is_admin() {
        "roleAdmin"
    } else {
        "roleViewer"
    };

    // Brand block.
    ui.add_space(16.0);
    if collapsed {
        ui.vertical_centered(|ui| {
            widgets::brand_mark(ui, 38.0);
        });
    } else {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            widgets::brand_mark(ui, 38.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(s.get("appName"))
                        .font(fonts::semibold(theme::FONT_MD))
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(widgets::truncate(s.get("tagline"), 22))
                        .size(theme::FONT_XS)
                        .color(theme::SIDER_MUTED),
                );
            });
        });
    }
    ui.add_space(18.0);

    // Subtle divider under brand.
    let div_rect = ui.available_rect_before_wrap();
    ui.painter().line_segment(
        [
            egui::pos2(div_rect.left() + 14.0, div_rect.top()),
            egui::pos2(div_rect.right() - 14.0, div_rect.top()),
        ],
        Stroke::new(1.0_f32, theme::SIDER_BORDER),
    );
    ui.add_space(12.0);

    let mut target: Option<Page> = None;
    let pages = [
        Page::Overview,
        Page::Devices,
        Page::Live,
        Page::Attendance,
        Page::Employees,
    ];
    for page in pages {
        if nav_item(
            ui,
            page_icon(page),
            s.get(page.title_key()),
            page == app.page,
            collapsed,
        )
        .clicked()
        {
            target = Some(page);
        }
        ui.add_space(3.0);
    }
    if app.is_admin() {
        ui.add_space(10.0);
        if !collapsed {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(
                    RichText::new(s.get("navAdmin").to_uppercase())
                        .font(fonts::semibold(10.5))
                        .color(theme::SIDER_MUTED),
                );
            });
            ui.add_space(4.0);
        }
        if nav_item(
            ui,
            page_icon(Page::Admin),
            s.get(Page::Admin.title_key()),
            app.page == Page::Admin,
            collapsed,
        )
        .clicked()
        {
            target = Some(Page::Admin);
        }
    }

    // Bottom account footer.
    let mut logout = false;
    let footer_h = if collapsed { 104.0 } else { 108.0 };
    let spacer = (ui.available_height() - footer_h).max(8.0);
    ui.add_space(spacer);
    egui::Frame::new()
        .fill(theme::SIDER_FOOTER_BG)
        .inner_margin(Margin::symmetric(if collapsed { 10 } else { 14 }, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if collapsed {
                ui.vertical_centered(|ui| {
                    widgets::user_avatar(ui, &actor, 34.0)
                        .on_hover_text(format!("{actor} ({})", s.get(role_key)));
                    ui.add_space(8.0);
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(38.0, 32.0), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let hover_t = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
                    let bg =
                        lerp_color_u(Color32::from_rgb(24, 30, 44), theme::SIDER_HOVER, hover_t);
                    ui.painter().rect_filled(r, CornerRadius::same(7), bg);
                    icons::paint(ui.painter(), r.shrink(8.0), Icon::Logout, theme::SIDER_TEXT);
                    if resp.on_hover_text(s.get("logout")).clicked() {
                        logout = true;
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    widgets::user_avatar(ui, &actor, 34.0);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new(widgets::truncate(&actor, 16))
                                .font(fonts::semibold(13.5))
                                .color(Color32::WHITE),
                        );
                        ui.label(
                            RichText::new(s.get(role_key))
                                .size(11.5)
                                .color(theme::SIDER_MUTED),
                        );
                    });
                });
                ui.add_space(10.0);
                let width = ui.available_width();
                let (r, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let hover_t = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
                let bg = lerp_color_u(
                    Color32::from_rgb(24, 30, 44),
                    theme::DANGER.gamma_multiply(0.22),
                    hover_t,
                );
                let fg = lerp_color_u(theme::SIDER_TEXT, Color32::from_rgb(255, 163, 158), hover_t);
                ui.painter().rect_filled(r, CornerRadius::same(7), bg);
                let label = s.get("logout");
                let galley = ui.painter().layout_no_wrap(
                    label.to_string(),
                    egui::FontId::new(theme::FONT_SM, egui::FontFamily::Proportional),
                    fg,
                );
                let total_w = 15.0 + 7.0 + galley.size().x;
                let cx = r.center().x - total_w * 0.5;
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(
                        egui::pos2(cx + 7.5, r.center().y),
                        egui::vec2(15.0, 15.0),
                    ),
                    Icon::Logout,
                    fg,
                );
                ui.painter().galley(
                    egui::pos2(cx + 22.0, r.center().y - galley.size().y * 0.5),
                    galley,
                    fg,
                );
                if resp.clicked() {
                    logout = true;
                }
            }
        });

    if let Some(page) = target {
        app.go_page(page);
    }
    if logout {
        app.logout();
    }
}

fn nav_item(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    active: bool,
    collapsed: bool,
) -> egui::Response {
    let pad_x = if collapsed { 10.0 } else { 12.0 };
    let avail = ui.available_width();
    let width = (avail - pad_x * 2.0).max(40.0);
    let height = 38.0;
    let (outer, _) = ui.allocate_exact_size(egui::vec2(avail, height), Sense::hover());
    let rect = egui::Rect::from_center_size(outer.center(), egui::vec2(width, height));
    let response = ui
        .interact(rect, ui.id().with(("nav", label)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hover_t = ui
            .ctx()
            .animate_bool_responsive(response.id, !active && response.hovered());
        if active {
            painter.rect_filled(
                rect,
                CornerRadius::same(8),
                theme::PRIMARY.gamma_multiply(0.20),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(1.0_f32, theme::PRIMARY.gamma_multiply(0.42)),
                egui::StrokeKind::Inside,
            );
            let bar = egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.top() + 8.0),
                egui::pos2(rect.left() + 3.0, rect.bottom() - 8.0),
            );
            painter.rect_filled(bar, CornerRadius::same(2), theme::PRIMARY_HOVER);
        } else if hover_t > 0.01 {
            painter.rect_filled(
                rect,
                CornerRadius::same(8),
                theme::SIDER_HOVER.gamma_multiply(hover_t),
            );
        }
        let fg = if active {
            Color32::WHITE
        } else {
            lerp_color_u(theme::SIDER_TEXT, Color32::from_rgb(235, 240, 248), hover_t)
        };
        if collapsed {
            icons::paint(
                painter,
                egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
                icon,
                fg,
            );
        } else {
            icons::paint(
                painter,
                egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 22.0, rect.center().y),
                    egui::vec2(17.0, 17.0),
                ),
                icon,
                fg,
            );
            let font_id = if active {
                fonts::semibold(theme::FONT_SM)
            } else {
                egui::FontId::new(theme::FONT_SM, egui::FontFamily::Proportional)
            };
            painter.text(
                egui::pos2(rect.left() + 42.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                font_id,
                fg,
            );
        }
    }
    if collapsed {
        response.on_hover_text(label)
    } else {
        response
    }
}

fn lerp_color_u(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn header(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    let mut lang = app.prefs.language;
    let mut next_theme: Option<ThemeMode> = None;
    let mut logout = false;
    let mut toggle_sider = false;
    let actor = app
        .session
        .as_ref()
        .map(|session| session.principal.actor.clone())
        .unwrap_or_default();

    ui.horizontal(|ui| {
        let fold_icon = if app.prefs.sidebar_collapsed {
            Icon::MenuUnfold
        } else {
            Icon::MenuFold
        };
        if widgets::icon_button(ui, fold_icon, "Toggle menu").clicked() {
            toggle_sider = true;
        }
        ui.add_space(4.0);
        ui.label(RichText::new(s.get(app.page.title_key())).font(fonts::semibold(theme::FONT_MD)));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Sleek ghost user menu trigger with inline avatar.
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = widgets::CONTROL_H;
                ui.spacing_mut().button_padding = egui::vec2(8.0, 4.0);
                let visuals = ui.visuals_mut();
                visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                visuals.widgets.hovered.bg_stroke = Stroke::NONE;
                visuals.widgets.open.bg_stroke = Stroke::NONE;
                ui.menu_button(RichText::new(&actor).size(theme::FONT_SM), |ui| {
                    ui.set_min_width(184.0);
                    ui.horizontal(|ui| {
                        widgets::user_avatar(ui, &actor, 28.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&actor).font(fonts::semibold(theme::FONT_SM)));
                            ui.label(
                                RichText::new(s.get("loggedInAs"))
                                    .size(theme::FONT_XS)
                                    .color(theme::muted(ui)),
                            );
                        });
                    });
                    ui.separator();
                    if widgets::danger_small_button(ui, s.get("logout"), true).clicked() {
                        logout = true;
                        ui.close();
                    }
                });
            });
            widgets::user_avatar(ui, &actor, 24.0);

            // Light / Dark quick pill toggle (use actual rendered visuals so
            // System mode flips on the very first click).
            let is_dark = ui.visuals().dark_mode;
            let theme_icon = if is_dark { Icon::Moon } else { Icon::Sun };
            let theme_label = if is_dark {
                s.get("dark")
            } else {
                s.get("light")
            };
            if widgets::default_button(ui, Some(theme_icon), theme_label, true).clicked() {
                next_theme = Some(if is_dark {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                });
            }

            // Language picker uniformly sized to CONTROL_H.
            widgets::combo_box(
                ui,
                "header_language",
                126.0,
                i18n::language_name(lang),
                |ui| {
                    for option in Language::ALL {
                        ui.selectable_value(&mut lang, option, i18n::language_name(option));
                    }
                },
            );
            icons::draw(ui, 16.0, Icon::Globe, theme::muted(ui));
        });
    });

    if toggle_sider {
        app.toggle_sidebar();
    }
    if logout {
        app.logout();
    }
    if lang != app.prefs.language {
        app.set_language(lang);
    }
    if let Some(theme_mode) = next_theme {
        app.set_theme(theme_mode);
    }
}

fn boot_screen(app: &AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    ui.add_space((ui.available_height() * 0.34).max(20.0));
    ui.vertical_centered(|ui| {
        widgets::brand_mark(ui, 56.0);
        ui.add_space(12.0);
        ui.label(
            RichText::new(s.get("appName"))
                .font(fonts::semibold(26.0))
                .color(theme::PRIMARY),
        );
        ui.add_space(12.0);
        ui.spinner();
        ui.label(
            RichText::new(s.get("loading"))
                .size(14.0)
                .color(theme::muted(ui)),
        );
    });
}

fn fatal_screen(app: &AppState, ui: &mut egui::Ui) {
    let s = app.bundle;
    ui.add_space((ui.available_height() * 0.25).max(20.0));
    let avail_w = ui.available_width();
    ui.horizontal(|ui| {
        let card_w = 560.0_f32.min((avail_w - 24.0).max(280.0));
        ui.add_space(((avail_w - card_w) * 0.5).max(12.0));
        ui.vertical(|ui| {
            ui.set_width(card_w);
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    icons::draw(ui, 22.0, Icon::Warning, theme::DANGER);
                    ui.label(
                        RichText::new(s.get("error"))
                            .font(fonts::semibold(20.0))
                            .color(theme::DANGER),
                    );
                });
                ui.add_space(8.0);
                if let Some(err) = &app.fatal_error {
                    ui.label(err);
                }
            });
        });
    });
}

/// Dimmed full-screen modal backdrop + centered Ant Design confirmation card.
fn confirm_dialog(app: &mut AppState, ctx: &egui::Context) {
    let Some(confirm) = app.confirm.clone() else {
        return;
    };
    let s = app.bundle;
    let dark = ctx.style().visuals.dark_mode;
    let screen = ctx.screen_rect();
    let mut decision: Option<bool> = None;

    // Backdrop click-blocker.
    egui::Area::new(egui::Id::new("confirm_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, theme::backdrop_color());
            if resp.clicked() {
                decision = Some(false);
            }
        });

    egui::Area::new(egui::Id::new("confirm_modal"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::card_bg_dark(dark))
                .stroke(Stroke::new(1.0_f32, theme::border_dark(dark)))
                .corner_radius(CornerRadius::same(12))
                .shadow(theme::popup_shadow(dark))
                .inner_margin(Margin::same(22))
                .show(ui, |ui| {
                    ui.set_width(440.0);
                    ui.horizontal(|ui| {
                        let (badge_rect, _) =
                            ui.allocate_exact_size(egui::vec2(38.0, 38.0), Sense::hover());
                        ui.painter().rect_filled(
                            badge_rect,
                            CornerRadius::same(10),
                            theme::DANGER.gamma_multiply(0.14),
                        );
                        icons::paint(
                            ui.painter(),
                            badge_rect.shrink(9.0),
                            Icon::Warning,
                            theme::DANGER,
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new(&confirm.title).font(fonts::semibold(17.0)));
                    });
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(&confirm.body)
                            .size(14.0)
                            .color(theme::muted(ui)),
                    );
                    ui.add_space(18.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::danger_button(ui, None, &confirm.ok_label, true).clicked() {
                            decision = Some(true);
                        }
                        if widgets::default_button(ui, None, s.get("cancel"), true).clicked() {
                            decision = Some(false);
                        }
                    });
                });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        decision = Some(false);
    }
    match decision {
        Some(true) => {
            app.confirm = None;
            run_confirmed(app, confirm.action);
        }
        Some(false) => app.confirm = None,
        None => {}
    }
}

fn run_confirmed(app: &mut AppState, action: ConfirmAction) {
    match action {
        ConfirmAction::Backfill { ip, port } => {
            app.send(Command::StartBackfill { ip, port });
        }
        ConfirmAction::DeleteUser { id } => {
            app.admin.users_busy = true;
            app.send(Command::DeleteUser { id });
        }
        ConfirmAction::RevokeKey { id } => {
            app.admin.keys_busy = true;
            app.send(Command::RevokeApiKey { id });
        }
        ConfirmAction::RestoreBackup => {
            // Keep the selected file so a failed restore can be retried
            // without picking it again.
            if let Some((_, bytes)) = app.admin.restore_file.clone() {
                app.admin.restore_busy = true;
                app.send(Command::RestoreDatabase { bytes });
            } else {
                let text = app.bundle.get("restoreSelectFile");
                app.toast(text, true);
            }
        }
    }
}
