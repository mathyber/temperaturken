#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod collector;
mod icons;
mod model;
mod sensors;
mod theme;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Temperaturken")
            .with_inner_size([1040.0, 680.0])
            .with_min_inner_size([380.0, 320.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .expect("встроенная иконка повреждена"),
            ),
        ..Default::default()
    };

    eframe::run_native(
        "Temperaturken",
        options,
        Box::new(|cc| Ok(Box::new(app::TempApp::new(cc)))),
    )
}
