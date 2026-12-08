#![cfg_attr(all(not(debug_assertions),target_os="windows"),windows_subsystem="windows")]
mod api;
mod data;
mod export;
mod ui;

fn main()->eframe::Result<()> {
    let options=eframe::NativeOptions {
        viewport:eframe::egui::ViewportBuilder::default().with_inner_size([1120.0,780.0]).with_min_inner_size([850.0,620.0]),
        ..Default::default()
    };
    eframe::run_native("OmniNotice | 泛用型公告產生器",options,Box::new(|cc|Ok(Box::new(ui::App::new(cc)))))
}
