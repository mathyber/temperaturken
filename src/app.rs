use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, pos2, vec2, viewport::ResizeDirection, Align, Align2, Button, Color32, CursorIcon,
    Frame, Id, Label, LayerId, Layout, Margin, Mesh, Order, Painter, PointerButton, Pos2, Rect,
    RichText, Rounding, ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder, ViewportCommand,
};

use crate::installer::{self, Installer};
use crate::model::{Device, Snapshot};
use crate::theme::*;
use crate::{collector, elevation, icons};

const TILE_MIN_W: f32 = 300.0;
const GAP: f32 = 24.0;
const PAD: f32 = 18.0;
const SIDE: f32 = 28.0;
const HEADER_H: f32 = 118.0;
/// Ширина зоны у края окна, за которую можно тянуть размер.
const RESIZE_EDGE: f32 = 6.0;

pub struct TempApp {
    shared: Arc<Mutex<Snapshot>>,
    installer: Installer,
}

impl TempApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(visuals());

        let shared = Arc::new(Mutex::new(Snapshot::default()));
        collector::spawn(shared.clone(), cc.egui_ctx.clone());
        Self { shared, installer: Installer::default() }
    }
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.extreme_bg_color = BG_RAISED;
    v.override_text_color = Some(TEXT);
    v.window_rounding = Rounding::ZERO;
    v.menu_rounding = Rounding::ZERO;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = Rounding::ZERO;
    }
    v
}

impl eframe::App for TempApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(BG).to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let snap = self.shared.lock().unwrap().clone();

        egui::TopBottomPanel::top("header")
            .exact_height(HEADER_H)
            .frame(Frame::none().fill(BG).inner_margin(Margin { left: SIDE, right: 12.0, top: 10.0, bottom: 0.0 }))
            .show_separator_line(false)
            .show(ctx, |ui| header(ui, &snap, &self.installer));

        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG).inner_margin(Margin { left: SIDE - 3.0, right: SIDE - 3.0, top: 8.0, bottom: 16.0 }))
            .show(ctx, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    // Отступ, чтобы толстые рамки крайних плиток не обрезались областью прокрутки.
                    Frame::none().inner_margin(Margin::same(3.0)).show(ui, |ui| body(ui, &snap));
                });
            });

        window_outline(ctx);
        resize_handles(ctx);
    }
}

// ───────────────────────────── Шапка ─────────────────────────────

fn header(ui: &mut Ui, snap: &Snapshot, installer: &Installer) {
    let rect = ui.max_rect();

    // Перетаскивание окна за шапку (регистрируется первым — кнопки поверх получат клики сами).
    let drag = ui.interact(rect, Id::new("window-drag"), Sense::click_and_drag());
    if drag.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        toggle_maximized(ui.ctx());
    }

    let painter = ui.painter();
    max_temperature(painter, rect.left_top(), snap);
    painter.text(
        pos2(rect.center().x, rect.top() + 18.0),
        Align2::CENTER_CENTER,
        "TEMPERATURKEN",
        semibold(20.0),
        TEXT,
    );

    window_buttons(ui, rect);

    let bar = Rect::from_min_max(pos2(rect.left() + 196.0, rect.top() + 52.0), pos2(rect.right() - 12.0, rect.top() + 88.0));
    status_bar(ui, bar, snap, installer);
}

fn max_temperature(p: &Painter, origin: Pos2, snap: &Snapshot) {
    let hot = snap.devices.iter().filter_map(Device::hottest).reduce(f32::max);
    let (text, color) = match hot {
        Some(t) => (format!("{t:.0}"), temp_color(t)),
        None => ("—".to_string(), MUTED),
    };

    let number = p.layout_no_wrap(text, semibold(64.0), color);
    let number_rect = Rect::from_min_size(origin + vec2(-3.0, -6.0), number.size());
    p.galley(number_rect.min, number, color);
    p.text(
        pos2(number_rect.right() + 2.0, number_rect.top() + 30.0),
        Align2::LEFT_TOP,
        "°C",
        regular(26.0),
        color,
    );
    for (i, line) in ["максимальная", "температура"].iter().enumerate() {
        p.text(origin + vec2(1.0, 68.0 + i as f32 * 16.0), Align2::LEFT_TOP, *line, semibold(13.0), MUTED);
    }
}

#[derive(Clone, Copy)]
enum WindowButton {
    Minimize,
    Maximize,
    Close,
}

fn window_buttons(ui: &mut Ui, header: Rect) {
    let size = vec2(40.0, 30.0);
    let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let buttons = [WindowButton::Close, WindowButton::Maximize, WindowButton::Minimize];

    for (i, kind) in buttons.into_iter().enumerate() {
        let right = header.right() - 4.0 - i as f32 * (size.x + 4.0);
        let rect = Rect::from_min_size(pos2(right - size.x, header.top() - 4.0), size);
        let resp = ui.interact(rect, Id::new(("window-button", i)), Sense::click());
        let p = ui.painter();

        if resp.hovered() {
            let fill = if matches!(kind, WindowButton::Close) { CLOSE_HOVER } else { Color32::from_white_alpha(28) };
            p.rect_filled(rect, 0.0, fill);
        }

        let c = rect.center();
        let s = Stroke::new(3.5_f32, TEXT);
        match kind {
            WindowButton::Minimize => {
                p.line_segment([pos2(c.x - 10.0, c.y + 3.0), pos2(c.x + 10.0, c.y + 3.0)], Stroke::new(4.5_f32, TEXT));
            }
            WindowButton::Maximize if maximized => {
                p.rect_stroke(Rect::from_center_size(c + vec2(3.0, -3.0), vec2(13.0, 11.0)), 2.0, Stroke::new(2.5_f32, TEXT));
                let front = Rect::from_center_size(c + vec2(-2.0, 2.0), vec2(13.0, 11.0));
                p.rect_filled(front, 2.0, if resp.hovered() { Color32::from_rgb(0x1d, 0x1e, 0x48) } else { BG });
                p.rect_stroke(front, 2.0, Stroke::new(2.5_f32, TEXT));
            }
            WindowButton::Maximize => {
                p.rect_stroke(Rect::from_center_size(c, vec2(16.0, 13.0)), 3.0, s);
            }
            WindowButton::Close => {
                let d = 7.0;
                p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], s);
                p.line_segment([c + vec2(d, -d), c + vec2(-d, d)], s);
            }
        }

        if resp.clicked() {
            let ctx = ui.ctx();
            match kind {
                WindowButton::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                WindowButton::Maximize => toggle_maximized(ctx),
                WindowButton::Close => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }
}

fn toggle_maximized(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
}

/// Длинная плашка под заголовком: состояние, предупреждения и действия.
fn status_bar(ui: &mut Ui, rect: Rect, snap: &Snapshot, installer: &Installer) {
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(BORDER_W, BORDER));
    let inner = rect.shrink2(vec2(14.0, 4.0));

    ui.allocate_new_ui(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        // Справа — кнопки действий, слева — текст (обрезается, если не влезает).
        let message: (String, Color32);
        if !snap.ready {
            message = ("Читаю датчики…".into(), MUTED);
        } else if !snap.elevated {
            if action(ui, "Перезапустить от администратора") && elevation::relaunch_elevated() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            message = ("Нет прав администратора — температуры процессора и дисков недоступны".into(), WARN);
        } else if snap.pawnio_missing {
            match installer.state() {
                installer::State::Running => {
                    ui.spinner();
                    message = ("Идёт установка PawnIO — следуйте указаниям установщика".into(), TEXT_DIM);
                }
                state => {
                    if action(ui, "Что это?") {
                        elevation::open_url("https://pawnio.eu");
                    }
                    if action(ui, "Установить драйвер") {
                        installer.start(ui.ctx().clone());
                    }
                    message = match state {
                        installer::State::Failed(why) => (format!("Установка PawnIO не удалась: {why}"), WARN),
                        installer::State::Finished => ("Установщик закрыт, но драйвер PawnIO не найден".into(), WARN),
                        _ => ("Для температур процессора нужен драйвер PawnIO (бесплатный, с подписью)".into(), WARN),
                    };
                }
            }
        } else if let Some(note) = snap.notes.first() {
            message = (note.clone(), WARN);
        } else if snap.sources.is_empty() {
            message = ("Источники данных не найдены".into(), MUTED);
        } else {
            message = (format!("Источники: {}", snap.sources.join(" · ")), MUTED);
        }

        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let label = ui.add(Label::new(RichText::new(&message.0).font(semibold(14.0)).color(message.1)).truncate());
            if snap.notes.len() > 1 {
                label.on_hover_text(snap.notes.join("\n"));
            }
        });
    });
}

/// Плоская кнопка в стиле рамок интерфейса.
fn action(ui: &mut Ui, text: &str) -> bool {
    ui.add(
        Button::new(RichText::new(text).font(semibold(13.0)).color(TEXT))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(2.0_f32, BORDER))
            .rounding(Rounding::ZERO)
            .min_size(vec2(0.0, 24.0)),
    )
    .clicked()
}

// ───────────────────────────── Плитки ─────────────────────────────

fn body(ui: &mut Ui, snap: &Snapshot) {
    if !snap.ready {
        return;
    }
    if snap.devices.is_empty() {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Датчики температуры не найдены").font(semibold(16.0)).color(TEXT_DIM));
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
        .stroke(Stroke::new(BORDER_W, BORDER))
        .inner_margin(Margin::same(PAD))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                let inner_w = width - PAD * 2.0;
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 6.0;

                // Шапка: иконка, имя, крупная температура
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(54.0, 54.0), Sense::hover());
                    icons::draw(ui.painter(), rect, d.kind, hot_color);
                    ui.add_space(6.0);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{hot:.0}°")).font(semibold(36.0)).color(hot_color));
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.add_space(8.0);
                            ui.add(Label::new(RichText::new(&d.name).font(semibold(15.0)).color(TEXT)).truncate())
                                .on_hover_text(format!("{}\nисточник: {}", d.name, d.source));
                            ui.add(Label::new(RichText::new(d.kind.label()).font(regular(13.0)).color(MUTED)).truncate());
                        });
                    });
                });

                ui.add_space(4.0);
                sparkline(ui, &d.history, inner_w, hot_color);
                ui.add_space(6.0);

                for s in &d.sensors {
                    ui.allocate_ui_with_layout(vec2(inner_w, 18.0), Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{:.0}°C", s.value)).font(semibold(14.0)).color(temp_color(s.value)));
                        ui.label(
                            RichText::new(format!("мин {:.0} · макс {:.0}", s.min, s.max))
                                .font(regular(12.0))
                                .color(MUTED),
                        );
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(Label::new(RichText::new(&s.name).font(regular(14.0)).color(TEXT_DIM)).truncate());
                        });
                    });
                    bar(ui, s.value, inner_w);
                }
            })
        });
}

fn bar(ui: &mut Ui, value: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, TRACK);
    let frac = (value / 105.0).clamp(0.02, 1.0);
    p.rect_filled(Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height())), 0.0, temp_color(value));
}

fn sparkline(ui: &mut Ui, history: &[f32], width: f32, color: Color32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, BG_RAISED);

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
        .map(|(i, v)| pos2(x0 + step * i as f32, rect.bottom() - 4.0 - (v - lo) / span * (rect.height() - 8.0)))
        .collect();

    let mut mesh = Mesh::default();
    let top = color.gamma_multiply(0.30);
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
    p.add(Shape::line(points, Stroke::new(1.8_f32, color)));

    if resp.hovered() {
        let max = history.iter().copied().fold(f32::MIN, f32::max);
        let min = history.iter().copied().fold(f32::MAX, f32::min);
        resp.on_hover_text(format!("последние {} с: мин {min:.0}°C, макс {max:.0}°C", history.len()));
    }
}

// ───────────────────────── Рамка окна без декораций ─────────────────────────

fn window_outline(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("window-outline")));
    painter.rect_stroke(ctx.screen_rect().shrink(0.5), 0.0, Stroke::new(1.0_f32, BORDER.gamma_multiply(0.6)));
}

/// У окна без системной рамки нет краёв для изменения размера — рисуем их сами.
fn resize_handles(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let r = ctx.screen_rect();
    let (l, rt) = (pos.x < r.left() + RESIZE_EDGE, pos.x > r.right() - RESIZE_EDGE);
    let (t, b) = (pos.y < r.top() + RESIZE_EDGE, pos.y > r.bottom() - RESIZE_EDGE);

    let (dir, cursor) = match (l, rt, t, b) {
        (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNwSe),
        (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeNwSe),
        (_, true, true, _) => (ResizeDirection::NorthEast, CursorIcon::ResizeNeSw),
        (true, _, _, true) => (ResizeDirection::SouthWest, CursorIcon::ResizeNeSw),
        (true, ..) => (ResizeDirection::West, CursorIcon::ResizeHorizontal),
        (_, true, ..) => (ResizeDirection::East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (ResizeDirection::North, CursorIcon::ResizeVertical),
        (_, _, _, true) => (ResizeDirection::South, CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}
