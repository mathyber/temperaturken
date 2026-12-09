use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, pos2, vec2, Align, Color32, Frame, Label, Layout, Margin, Mesh, RichText, Rounding,
    ScrollArea, Sense, Shape, Stroke, Ui,
};

use crate::model::{Device, Snapshot};
use crate::theme::*;
use crate::{collector, icons};

const TILE_MIN_W: f32 = 300.0;
const GAP: f32 = 14.0;
const PAD: f32 = 16.0;

pub struct TempApp {
    shared: Arc<Mutex<Snapshot>>,
}

impl TempApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = TILE;
        visuals.override_text_color = Some(TEXT);
        cc.egui_ctx.set_visuals(visuals);

        let shared = Arc::new(Mutex::new(Snapshot::default()));
        collector::spawn(shared.clone(), cc.egui_ctx.clone());
        Self { shared }
    }
}

impl eframe::App for TempApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let snap = self.shared.lock().unwrap().clone();

        egui::TopBottomPanel::top("header")
            .frame(Frame::none().fill(BG).inner_margin(Margin::symmetric(20.0, 14.0)))
            .show_separator_line(false)
            .show(ctx, |ui| header(ui, &snap));

        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG).inner_margin(Margin {
                left: 20.0,
                right: 20.0,
                top: 4.0,
                bottom: 20.0,
            }))
            .show(ctx, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| body(ui, &snap));
            });
    }
}

fn header(ui: &mut Ui, snap: &Snapshot) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Temperaturken").size(22.0).strong().color(TEXT));

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(hot) = snap.devices.iter().filter_map(Device::hottest).reduce(f32::max) {
                ui.label(RichText::new(format!("{hot:.0}°C")).size(20.0).strong().color(temp_color(hot)));
                ui.label(RichText::new("максимум сейчас").size(12.0).color(MUTED));
            }
        });
    });

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if snap.sources.is_empty() {
            ui.label(RichText::new("источники: —").size(12.0).color(MUTED));
        } else {
            ui.label(RichText::new("источники:").size(12.0).color(MUTED));
            for src in &snap.sources {
                chip(ui, src);
            }
        }
    });

    if snap.ready && !snap.lhm_active {
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "Подсказка: для температур ядер CPU, чипсета и VRM запустите LibreHardwareMonitor \
                 (от администратора) — Temperaturken подхватит его данные автоматически.",
            )
            .size(12.0)
            .color(MUTED),
        );
    }

    for note in &snap.notes {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("⚠ {note}")).size(12.0).color(temp_color(80.0)));
            if snap.need_admin && ui.small_button("Перезапустить от администратора").clicked() {
                if restart_as_admin() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
    }
}

fn chip(ui: &mut Ui, text: &str) {
    Frame::none()
        .fill(ACCENT.gamma_multiply(0.15))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(ACCENT));
        });
}

fn body(ui: &mut Ui, snap: &Snapshot) {
    if !snap.ready {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| ui.label(RichText::new("Читаю датчики…").color(MUTED)));
        return;
    }
    if snap.devices.is_empty() {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Датчики температуры не найдены").size(16.0).color(TEXT_DIM));
            ui.label(
                RichText::new("Запустите LibreHardwareMonitor или Temperaturken от администратора.")
                    .color(MUTED),
            );
        });
        return;
    }

    let avail = ui.available_width();
    let cols = (((avail + GAP) / (TILE_MIN_W + GAP)).floor() as usize).max(1);
    let tile_w = ((avail - GAP * (cols - 1) as f32) / cols as f32).floor();

    for row in snap.devices.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for device in row {
                tile(ui, device, tile_w);
            }
        });
        ui.add_space(GAP);
    }
}

fn tile(ui: &mut Ui, d: &Device, width: f32) {
    let hot = d.hottest().unwrap_or(0.0);
    let hot_color = temp_color(hot);

    Frame::none()
        .fill(TILE)
        .stroke(Stroke::new(1.0_f32, TILE_BORDER))
        .rounding(Rounding::same(14.0))
        .inner_margin(Margin::same(PAD))
        .show(ui, |ui| ui.vertical(|ui| {
            let inner_w = width - PAD * 2.0;
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing.y = 6.0;

            // Шапка: иконка, имя, крупная температура
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(54.0, 54.0), Sense::hover());
                icons::draw(ui.painter(), rect, d.kind, hot_color);
                ui.add_space(4.0);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{hot:.0}°")).size(32.0).strong().color(hot_color));
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.add_space(8.0);
                        ui.add(Label::new(RichText::new(&d.name).size(15.0).strong().color(TEXT)).truncate())
                            .on_hover_text(format!("{}\nисточник: {}", d.name, d.source));
                        ui.label(RichText::new(d.kind.label()).size(12.0).color(MUTED));
                    });
                });
            });

            ui.add_space(4.0);
            sparkline(ui, &d.history, inner_w, hot_color);
            ui.add_space(6.0);

            for s in &d.sensors {
                ui.allocate_ui_with_layout(
                    vec2(inner_w, 18.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(format!("{:.0}°C", s.value))
                                .size(13.0)
                                .strong()
                                .color(temp_color(s.value)),
                        );
                        ui.label(
                            RichText::new(format!("мин {:.0} · макс {:.0}", s.min, s.max))
                                .size(11.0)
                                .color(MUTED),
                        );
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(Label::new(RichText::new(&s.name).size(13.0).color(TEXT_DIM)).truncate());
                        });
                    },
                );
                bar(ui, s.value, inner_w);
            }
        }));
}

fn bar(ui: &mut Ui, value: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, TRACK);
    let frac = (value / 105.0).clamp(0.02, 1.0);
    let fill = egui::Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height()));
    p.rect_filled(fill, 2.0, temp_color(value));
}

fn sparkline(ui: &mut Ui, history: &[f32], width: f32, color: Color32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, BG.gamma_multiply(0.9));

    if history.len() < 2 {
        return;
    }
    let lo = history.iter().copied().fold(f32::MAX, f32::min) - 2.0;
    let hi = history.iter().copied().fold(f32::MIN, f32::max) + 2.0;
    let span = (hi - lo).max(6.0);

    // Последняя точка всегда у правого края, график "въезжает" справа.
    const SLOTS: usize = 120;
    let step = rect.width() / (SLOTS - 1) as f32;
    let x0 = rect.right() - step * (history.len() - 1) as f32;
    let points: Vec<_> = history
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let y = rect.bottom() - 4.0 - (v - lo) / span * (rect.height() - 8.0);
            pos2(x0 + step * i as f32, y)
        })
        .collect();

    // Заливка под линией
    let mut mesh = Mesh::default();
    let top = color.gamma_multiply(0.28);
    let bottom = color.gamma_multiply(0.02);
    for w in points.windows(2) {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(w[0], top);
        mesh.colored_vertex(w[1], top);
        mesh.colored_vertex(pos2(w[1].x, rect.bottom()), bottom);
        mesh.colored_vertex(pos2(w[0].x, rect.bottom()), bottom);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    p.add(Shape::mesh(mesh));
    p.add(Shape::line(points, Stroke::new(1.6_f32, color)));

    if resp.hovered() {
        let max = history.iter().copied().fold(f32::MIN, f32::max);
        let min = history.iter().copied().fold(f32::MAX, f32::min);
        resp.on_hover_text(format!(
            "последние {} с: мин {min:.0}°C, макс {max:.0}°C",
            history.len()
        ));
    }
}

/// Перезапуск через UAC. Возвращает true, если процесс запустился.
fn restart_as_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let path = exe.display().to_string().replace('\'', "''");
    std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &format!("Start-Process -FilePath '{path}' -Verb RunAs"),
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
