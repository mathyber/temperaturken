#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod collector;
mod elevation;
mod icons;
mod installer;
mod measurements;
mod measurements_view;
mod model;
mod sensors;
mod theme;

fn main() -> eframe::Result<()> {
    // Как AIDA64/HWiNFO: сразу просим права администратора (нужны для CPU и дисков).
    // Если пользователь откажется в окне UAC — работаем в ограниченном режиме.
    let no_elevate = std::env::args().any(|a| a == elevation::NO_ELEVATE_ARG);
    if !no_elevate && !elevation::is_elevated() && elevation::relaunch_elevated() {
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Temperaturken")
            .with_inner_size([1040.0, 680.0])
            .with_min_inner_size([560.0, 360.0])
            // Своя шапка с кнопками окна, как в макете.
            .with_decorations(false)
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
