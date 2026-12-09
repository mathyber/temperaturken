use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, viewport::ResizeDirection, Align, Align2, Button, Color32, CursorIcon,
    Frame, Id, Label, LayerId, Layout, Margin, Mesh, Order, Painter, PointerButton, Pos2, Rect,
    RichText, Rounding, ScrollArea, Sense, style::ScrollStyle, Shape, Stroke, Ui, UiBuilder, ViewportCommand,
};

use crate::installer::{self, Installer};
use crate::measurements::{self, Measurement, Store};
use crate::measurements_view::{self, MeasurementsUi};
use crate::model::{Device, Snapshot};
use crate::theme::*;
use crate::{collector, elevation, icons};

const TILE_MIN_W: f32 = 300.0;
const GAP: f32 = 24.0;
const PAD: f32 = 18.0;
pub const SIDE: f32 = 28.0;
/// Отступ полосы прокрутки от правого края окна.
pub const SCROLL_EDGE: f32 = 8.0;
const HEADER_H: f32 = 136.0;
/// Ширина зоны у края окна, за которую можно тянуть размер.
const RESIZE_EDGE: f32 = 6.0;

#[derive(Clone, Copy, PartialEq)]
enum View {
    Sensors,
    Measurements,
}

/// Что нажали в строке состояния — выполняется после отрисовки шапки.
#[derive(Default)]
struct BarActions {
    save_measurement: bool,
    toggle_measurements: bool,
}

/// Короткое сообщение в строке состояния (например, «Замер сохранён»).
struct Toast {
    text: String,
    color: Color32,
    shown_at: Instant,
}

const TOAST_TIME: Duration = Duration::from_secs(5);

pub struct TempApp {
    shared: Arc<Mutex<Snapshot>>,
    installer: Installer,
    /// Естественная (без растяжения) высота каждой плитки с прошлого кадра — по ней
    /// выравниваем плитки одной строки под самую высокую.
    tile_heights: HashMap<String, f32>,
    view: View,
    store: Store,
    measurements_ui: MeasurementsUi,
    toast: Option<Toast>,
}

impl TempApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(visuals());
        // Полоса прокрутки видна всегда, когда есть что прокручивать, но не занимает места:
        // она лежит в правом поле окна. Поэтому поля слева и справа одинаковые и не «прыгают»,
        // когда полоса появляется.
        cc.egui_ctx.style_mut(|s| {
            s.spacing.scroll = ScrollStyle {
                floating: true,
                floating_width: 6.0,
                floating_allocated_width: 0.0,
                dormant_background_opacity: 1.0,
                dormant_handle_opacity: 1.0,
                active_background_opacity: 1.0,
                active_handle_opacity: 1.0,
                ..ScrollStyle::solid()
            }
        });

        let shared = Arc::new(Mutex::new(Snapshot::default()));
        collector::spawn(shared.clone(), cc.egui_ctx.clone());
        Self {
            shared,
            installer: Installer::default(),
            tile_heights: HashMap::new(),
            view: View::Sensors,
            store: Store::load(),
            measurements_ui: MeasurementsUi::default(),
            toast: None,
        }
    }

    fn save_measurement(&mut self, snap: &Snapshot) {
        if snap.devices.is_empty() {
            self.show_toast("Нечего сохранять — датчики ещё не найдены".into(), WARN);
            return;
        }
        let m = Measurement::from_snapshot(snap, Measurement::default_name());
        let (name, id, window) = (m.name.clone(), m.id, m.window_secs);
        self.store.add(m);

        if let Some(err) = &self.store.error {
            self.show_toast(format!("Замер не сохранён: {err}"), BAD);
            return;
        }
        // Удобный сценарий по умолчанию: только что сохранённое — «Было», текущие показания — «Стало».
        if self.measurements_ui.before.is_none() {
            self.measurements_ui.before = Some(id);
        }
        let window_text = measurements::window_text(window);
        if (window as usize) < collector::HISTORY_LEN {
            self.show_toast(format!("Сохранено «{name}», но среднее лишь за {window_text} — точнее через 2 мин"), WARN);
        } else {
            self.show_toast(format!("Сохранено «{name}» · среднее за {window_text}"), GOOD);
        }
    }

    fn show_toast(&mut self, text: String, color: Color32) {
        self.toast = Some(Toast { text, color, shown_at: Instant::now() });
    }
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.extreme_bg_color = INSET;
    v.override_text_color = Some(TEXT);
    v.window_rounding = Rounding::same(8.0);
    v.menu_rounding = Rounding::same(6.0);

    let w = &mut v.widgets;
    for (state, fill) in [
        (&mut w.inactive, BUTTON),
        (&mut w.hovered, BUTTON_HOVER),
        (&mut w.active, BUTTON_ACTIVE),
        (&mut w.open, BUTTON_HOVER),
    ] {
        state.rounding = Rounding::same(6.0);
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.expansion = 0.0;
    }
    w.noninteractive.rounding = Rounding::same(6.0);
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, CARD_BORDER);
    v
}

impl eframe::App for TempApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(BG).to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let snap = self.shared.lock().unwrap().clone();

        if self.toast.as_ref().is_some_and(|t| t.shown_at.elapsed() > TOAST_TIME) {
            self.toast = None;
        }
        if self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        let toast = self.toast.as_ref().map(|t| (t.text.as_str(), t.color));
        let actions = egui::TopBottomPanel::top("header")
            .exact_height(HEADER_H)
            .frame(Frame::none().fill(BG).inner_margin(Margin { left: SIDE, right: 12.0, top: 0.0, bottom: 0.0 }))
            .show_separator_line(false)
            .show(ctx, |ui| header(ui, &snap, &self.installer, self.view, self.store.items.len(), toast))
            .inner;

        if actions.save_measurement {
            self.save_measurement(&snap);
        }
        if actions.toggle_measurements {
            self.view = if self.view == View::Measurements { View::Sensors } else { View::Measurements };
        }

        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG).inner_margin(Margin { left: SIDE - 1.0, right: SCROLL_EDGE, top: 8.0, bottom: 16.0 }))
            .show(ctx, |ui| match self.view {
                View::Sensors => {
                    let heights = &mut self.tile_heights;
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        // Рамки крайних плиток не обрезаются; справа поле той же ширины, что слева
                        // (в нём же лежит полоса прокрутки).
                        Frame::none()
                            .inner_margin(Margin { left: 1.0, right: SIDE - SCROLL_EDGE, top: 1.0, bottom: 1.0 })
                            .show(ui, |ui| body(ui, &snap, heights));
                    });
                }
                View::Measurements => {
                    Frame::none()
                        .inner_margin(Margin { left: 1.0, right: 0.0, top: 1.0, bottom: 0.0 })
                        .show(ui, |ui| measurements_view::show(ui, &snap, &mut self.store, &mut self.measurements_ui));
                }
            });

        window_outline(ctx);
        resize_handles(ctx);
    }
}

// ───────────────────────────── Шапка ─────────────────────────────

fn header(
    ui: &mut Ui,
    snap: &Snapshot,
    installer: &Installer,
    view: View,
    saved_count: usize,
    toast: Option<(&str, Color32)>,
) -> BarActions {
    let rect = ui.max_rect();

    // Перетаскивание окна за шапку (регистрируется первым — кнопки поверх получат клики сами).
    let drag = ui.interact(rect, Id::new("window-drag"), Sense::click_and_drag());
    if drag.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        toggle_maximized(ui.ctx());
    }

    // Отступ сверху до цифр такой же, как слева (SIDE).
    let painter = ui.painter();
    let label_bottom = max_temperature(painter, pos2(rect.left(), rect.top() + SIDE), snap);
    // Верх заглавных букв заголовка — на той же линии, что и верх цифр.
    let title = painter.layout_no_wrap("TEMPERATURKEN".into(), semibold(TITLE_SIZE), TEXT);
    let title_baseline = rect.top() + SIDE + TITLE_SIZE * CAP_HEIGHT;
    painter.galley(
        pos2(rect.center().x - title.size().x / 2.0, title_baseline - baseline_of(&title)),
        title,
        TEXT,
    );

    window_buttons(ui);

    // Строка состояния — нижним краем на одной линии с подписью «максимальная температура».
    let bar_bottom = label_bottom + LABEL_BOTTOM_TRIM;
    let bar = Rect::from_min_max(
        pos2(rect.left() + 196.0, bar_bottom - STATUS_BAR_H),
        pos2(rect.right() - 16.0, bar_bottom),
    );
    status_bar(ui, bar, snap, installer, view, saved_count, toast)
}

/// Крупная максимальная температура. `origin` — где начинаются сами цифры (верх и левый край
/// их начертания), чтобы отступы от краёв окна были ровно такими, как заданы.
/// Возвращает нижний край подписи «максимальная температура».
fn max_temperature(p: &Painter, origin: Pos2, snap: &Snapshot) -> f32 {
    let hot = snap.devices.iter().filter_map(Device::hottest).reduce(f32::max);
    let (text, color) = match hot {
        Some(t) => (format!("{t:.0}"), temp_color(t)),
        None => ("—".to_string(), MUTED),
    };

    let number = p.layout_no_wrap(text, semibold(BIG_NUMBER), color);
    let unit = p.layout_no_wrap("°C".into(), regular(26.0), color);

    // Линия шрифта (baseline) — общая для цифры и "°C".
    let baseline = origin.y + BIG_NUMBER * DIGIT_HEIGHT;
    let number_pos = pos2(origin.x - BIG_NUMBER * DIGIT_SIDE_BEARING, baseline - baseline_of(&number));
    let unit_pos = pos2(number_pos.x + number.size().x + 4.0, baseline - baseline_of(&unit));

    // Во встроенном шрифте нет жирного начертания — утолщаем цифры, рисуя их со сдвигом.
    for (dx, dy) in BOLD_OFFSETS {
        p.galley(number_pos + vec2(dx, dy), number.clone(), color);
    }
    p.galley(unit_pos, unit, color);

    let mut bottom = baseline;
    for (i, line) in ["максимальная", "температура"].iter().enumerate() {
        let r = p.text(pos2(origin.x, baseline + 12.0 + i as f32 * 16.0), Align2::LEFT_TOP, *line, semibold(13.0), MUTED);
        bottom = r.bottom();
    }
    bottom
}

const BIG_NUMBER: f32 = 64.0;
/// Высота цифр и левый отступ первой цифры в долях размера шрифта (встроенный шрифт egui).
const DIGIT_HEIGHT: f32 = 0.735;
const DIGIT_SIDE_BEARING: f32 = 0.06;
const TITLE_SIZE: f32 = 20.0;
const STATUS_BAR_H: f32 = 40.0;
/// Поправка от нижнего края строки текста до нижнего края самих букв подписи.
const LABEL_BOTTOM_TRIM: f32 = -1.0;
/// Высота заглавных букв в долях размера шрифта.
const CAP_HEIGHT: f32 = 0.75;
const BOLD_OFFSETS: [(f32, f32); 5] = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (1.0, -0.7), (1.0, 0.7)];

/// Положение линии шрифта первой строки относительно верха galley.
fn baseline_of(galley: &egui::Galley) -> f32 {
    galley.rows.first().and_then(|r| r.glyphs.first()).map_or(galley.size().y * 0.8, |g| g.pos.y)
}

#[derive(Clone, Copy)]
enum WindowButton {
    Minimize,
    Maximize,
    Close,
}

/// Кнопки окна в стиле Windows 11: 46×32, вплотную к правому верхнему углу, тонкие значки.
fn window_buttons(ui: &mut Ui) {
    let screen = ui.ctx().screen_rect();
    let size = vec2(46.0, 32.0);
    let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let buttons = [WindowButton::Close, WindowButton::Maximize, WindowButton::Minimize];
    let p = ui.painter().with_clip_rect(screen);

    for (i, kind) in buttons.into_iter().enumerate() {
        let right = screen.right() - i as f32 * size.x;
        let rect = Rect::from_min_size(pos2(right - size.x, screen.top()), size);
        let resp = ui.interact(rect, Id::new(("window-button", i)), Sense::click());

        let is_close = matches!(kind, WindowButton::Close);
        let fill = match (is_close, resp.is_pointer_button_down_on(), resp.hovered()) {
            (true, true, _) => CLOSE_ACTIVE,
            (true, _, true) => CLOSE_HOVER,
            (false, true, _) => Color32::from_white_alpha(14),
            (false, _, true) => Color32::from_white_alpha(24),
            _ => Color32::TRANSPARENT,
        };
        p.rect_filled(rect, 0.0, fill);

        // Значки 10×10 px, линия 1 px — как у системных кнопок.
        let c = rect.center();
        let s = Stroke::new(1.0_f32, TEXT);
        let h = 5.0;
        match kind {
            WindowButton::Minimize => {
                p.line_segment([pos2(c.x - h, c.y), pos2(c.x + h, c.y)], s);
            }
            WindowButton::Maximize if maximized => {
                p.rect_stroke(Rect::from_min_size(c + vec2(-h + 2.0, -h), vec2(8.0, 8.0)), 1.5, s);
                let front = Rect::from_min_size(c + vec2(-h, -h + 2.0), vec2(8.0, 8.0));
                p.rect_filled(front, 1.5, if resp.hovered() { Color32::from_rgb(0x1b, 0x1c, 0x45) } else { BG });
                p.rect_stroke(front, 1.5, s);
            }
            WindowButton::Maximize => {
                p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.5, s);
            }
            WindowButton::Close => {
                p.line_segment([c + vec2(-h, -h), c + vec2(h, h)], s);
                p.line_segment([c + vec2(h, -h), c + vec2(-h, h)], s);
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
fn status_bar(
    ui: &mut Ui,
    rect: Rect,
    snap: &Snapshot,
    installer: &Installer,
    view: View,
    saved_count: usize,
    toast: Option<(&str, Color32)>,
) -> BarActions {
    ui.painter().rect(rect, CARD_ROUNDING - 2.0, CARD, Stroke::new(1.0_f32, CARD_BORDER));
    let inner = rect.shrink2(vec2(14.0, 6.0));
    let mut actions = BarActions::default();

    ui.allocate_new_ui(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        // Справа — постоянные кнопки замеров, затем кнопки по ситуации, слева — текст.
        let measurements_label = match (view, saved_count) {
            (View::Measurements, _) => "К датчикам".to_string(),
            (_, 0) => "Замеры".to_string(),
            (_, n) => format!("Замеры ({n})"),
        };
        if action(ui, &measurements_label) {
            actions.toggle_measurements = true;
        }
        if ui
            .add_enabled(snap.ready && !snap.devices.is_empty(), action_button("Сохранить замер"))
            .on_hover_text("Запомнить среднее, минимум и максимум каждого датчика за последние 2 минуты")
            .clicked()
        {
            actions.save_measurement = true;
        }

        let message: (String, Color32);
        if let Some((text, color)) = toast {
            message = (text.to_string(), color);
        } else if !snap.ready {
            message = ("Читаю датчики…".into(), MUTED);
        } else if !snap.elevated {
            if action(ui, "Перезапустить от администратора") && elevation::relaunch_elevated() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            message = ("Нет прав администратора — температура процессора недоступна".into(), WARN);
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
    actions
}

/// Обычная кнопка; цвета состояний задаются в `visuals()`.
fn action(ui: &mut Ui, text: &str) -> bool {
    ui.add(action_button(text)).clicked()
}

fn action_button(text: &str) -> Button<'static> {
    Button::new(RichText::new(text).font(semibold(13.0)).color(TEXT)).min_size(vec2(0.0, 26.0))
}

// ───────────────────────────── Плитки ─────────────────────────────

fn body(ui: &mut Ui, snap: &Snapshot, heights: &mut HashMap<String, f32>) {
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
    let tile_w = (avail - GAP * (cols - 1) as f32) / cols as f32;

    let mut changed = false;
    for row in snap.devices.chunks(cols) {
        // Все плитки строки тянем до самой высокой (по замерам прошлого кадра).
        let row_height = row.iter().filter_map(|d| heights.get(&d.id)).copied().fold(0.0, f32::max);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for device in row {
                let natural = tile(ui, device, tile_w, row_height);
                let old = heights.insert(device.id.clone(), natural);
                changed |= old.map_or(true, |h| (h - natural).abs() > 0.5);
            }
        });
        ui.add_space(GAP);
    }
    // Высота изменилась (новый датчик, другая ширина) — сразу перерисовать, чтобы выровнять строку.
    if changed {
        ui.ctx().request_repaint();
    }
}

/// Рисует плитку не ниже `min_height` (высота содержимого) и возвращает её естественную высоту.
fn tile(ui: &mut Ui, d: &Device, width: f32, min_height: f32) -> f32 {
    let hot = d.hottest().unwrap_or(0.0);
    let hot_color = temp_color(hot);

    Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, CARD_BORDER))
        .rounding(Rounding::same(CARD_ROUNDING))
        .inner_margin(Margin::same(PAD))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                let inner_w = width - PAD * 2.0;
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 6.0;

                // Шапка: иконка, имя, крупная температура
                ui.horizontal(|ui| {
                    // Плотная шапка: небольшие зазоры между иконкой, именем и температурой.
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(54.0, 54.0), Sense::hover());
                    icons::draw(ui.painter(), rect, d.kind, hot_color);
                    ui.add_space(4.0);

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

                // Высота по содержимому — до растяжения под соседей по строке.
                let natural = ui.min_rect().height();
                // add_space добавляет перед собой обычный промежуток между элементами — учитываем его.
                let pad = min_height - natural - ui.spacing().item_spacing.y;
                if pad > 0.0 {
                    ui.add_space(pad);
                }
                natural
            })
            .inner
        })
        .inner
}

fn bar(ui: &mut Ui, value: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, TRACK);
    let frac = (value / 105.0).clamp(0.02, 1.0);
    p.rect_filled(Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height())), 0.0, temp_color(value));
}

fn sparkline(ui: &mut Ui, history: &[f32], width: f32, color: Color32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, INSET);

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
    painter.rect_stroke(ctx.screen_rect().shrink(0.5), 0.0, Stroke::new(1.0_f32, CARD_BORDER));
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
