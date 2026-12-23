//! UI layer: overall layout and tabs.

mod attendance;
mod devices;
mod live;
mod logs;
mod settings;
mod side_panel;
mod status;
mod toolbar;

use std::time::Duration;

use eframe::egui;

use crate::state::{AppState, Tab};

impl eframe::App for AppState {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.on_frame();

        egui::TopBottomPanel::top("thanh_cong_cu").show(ctx, |ui| toolbar::show(self, ui));
        egui::TopBottomPanel::bottom("thanh_trang_thai").show(ctx, |ui| status::show(self, ui));
        egui::SidePanel::left("danh_sach_thiet_bi")
            .resizable(true)
            .default_width(340.0)
            .width_range(260.0..=560.0)
            .show(ctx, |ui| side_panel::show(self, ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            tab_bar(self, ui);
            ui.separator();
            match self.tab {
                Tab::Devices => devices::show(self, ui),
                Tab::Attendance => attendance::show(self, ui),
                Tab::Live => live::show(self, ui),
                Tab::Logs => logs::show(self, ui),
                Tab::Settings => settings::show(self, ui),
            }
        });

        let busy = self.scanning
            || !self.hist_busy.is_empty()
            || !self.probe_busy.is_empty()
            || self
                .traces
                .values()
                .any(|runtime| runtime.state.is_running());
        ctx.request_repaint_after(Duration::from_millis(if busy { 250 } else { 800 }));
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.save_blocking();
    }
}

fn tab_bar(app: &mut AppState, ui: &mut egui::Ui) {
    let s = app.t();
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut app.tab,
            Tab::Devices,
            format!("{} ({})", s.tab_devices, app.devices.len()),
        );
        ui.selectable_value(
            &mut app.tab,
            Tab::Attendance,
            format!("{} ({})", s.tab_attendance, app.records.len()),
        );
        let active = app
            .traces
            .values()
            .filter(|runtime| runtime.state.is_running())
            .count();
        ui.selectable_value(
            &mut app.tab,
            Tab::Live,
            format!("{} ({active})", s.tab_live),
        );
        ui.selectable_value(
            &mut app.tab,
            Tab::Logs,
            format!("{} ({})", s.tab_logs, app.logs.len()),
        );
        ui.selectable_value(&mut app.tab, Tab::Settings, s.tab_settings);
    });
}

/// Table row height based on the current font size (so text is not clipped).
pub(crate) fn row_height(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Body) + 8.0
}

/// Height of a table header row.
pub(crate) fn header_height(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Body) + 10.0
}
