//! Экран «Замеры»: список сохранённых замеров и сравнение «Было» → «Стало».

use eframe::egui::{
    self, vec2, Align, Color32, Frame, Grid, Key, Label, Layout, Margin, RichText, Rounding, ScrollArea, Sense,
    Stroke, TextEdit, Ui,
};

use crate::icons;
use crate::measurements::{self, DeviceComparison, Measurement, Store};
use crate::model::Snapshot;
use crate::theme::*;

const LIST_W: f32 = 300.0;

/// Что стоит в колонке «Стало»: текущие показания или сохранённый замер.
#[derive(Clone, Copy, PartialEq)]
pub enum After {
    Live,
    Saved(i64),
}

pub struct MeasurementsUi {
    pub before: Option<i64>,
    pub after: After,
    renaming: Option<(i64, String)>,
    /// Поле имени только что открыто — дать ему фокус один раз.
    focus_rename: bool,
    confirm_delete: Option<i64>,
}

impl Default for MeasurementsUi {
    fn default() -> Self {
        Self { before: None, after: After::Live, renaming: None, focus_rename: false, confirm_delete: None }
    }
}

pub fn show(ui: &mut Ui, snap: &Snapshot, store: &mut Store, st: &mut MeasurementsUi) {
    // Выбранное могло быть удалено.
    if st.before.is_some_and(|id| store.get(id).is_none()) {
        st.before = None;
    }
    if let After::Saved(id) = st.after {
        if store.get(id).is_none() {
            st.after = After::Live;
        }
    }

    let live = Measurement::from_snapshot(snap, "Сейчас".into());

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;

        ui.vertical(|ui| {
            ui.set_width(LIST_W);
            ScrollArea::vertical().id_salt("measurements-list").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(LIST_W - 14.0);
                list(ui, &live, store, st);
            });
        });

        ui.vertical(|ui| {
            ScrollArea::vertical().id_salt("measurements-compare").auto_shrink([false, false]).show(ui, |ui| {
                // Справа — зазор до полосы прокрутки, как на экране датчиков.
                Frame::none()
                    .inner_margin(Margin { left: 0.0, right: crate::app::SIDE - crate::app::SCROLL_EDGE, top: 1.0, bottom: 1.0 })
                    .show(ui, |ui| comparison(ui, &live, store, st));
            });
        });
    });

    confirm_delete_dialog(ui.ctx(), store, st);
}

/// Модальное подтверждение удаления: затемнение поверх окна и диалог по центру.
fn confirm_delete_dialog(ctx: &egui::Context, store: &mut Store, st: &mut MeasurementsUi) {
    let Some(id) = st.confirm_delete else { return };
    let Some(name) = store.get(id).map(|m| m.name.clone()) else {
        st.confirm_delete = None;
        return;
    };

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("delete-backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
            ui.allocate_rect(screen, Sense::click());
        });

    let mut decision = None;
    egui::Window::new("delete-confirm")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .frame(
            Frame::none()
                .fill(CARD)
                .stroke(Stroke::new(1.0_f32, CARD_BORDER))
                .rounding(Rounding::same(CARD_ROUNDING))
                .inner_margin(Margin::same(20.0)),
        )
        .show(ctx, |ui| {
            ui.set_width(340.0);
            ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
            ui.label(RichText::new("Удалить замер?").font(semibold(17.0)).color(TEXT));
            ui.add(Label::new(RichText::new(format!("«{name}» будет удалён без возможности восстановления.")).font(regular(14.0)).color(TEXT_DIM)).wrap());
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| {
                let delete = egui::Button::new(RichText::new("Удалить").font(semibold(14.0)).color(Color32::WHITE))
                    .fill(BAD.gamma_multiply(0.8))
                    .min_size(vec2(96.0, 30.0));
                if ui.add(delete).clicked() {
                    decision = Some(true);
                }
                let cancel = egui::Button::new(RichText::new("Отмена").font(regular(14.0)).color(TEXT)).min_size(vec2(96.0, 30.0));
                if ui.add(cancel).clicked() {
                    decision = Some(false);
                }
            });
        });

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        decision = Some(false);
    } else if ctx.input(|i| i.key_pressed(Key::Enter)) {
        decision = Some(true);
    }
    match decision {
        Some(true) => {
            store.remove(id);
            st.confirm_delete = None;
        }
        Some(false) => st.confirm_delete = None,
        None => {}
    }
}

// ───────────────────────────── Список ─────────────────────────────

fn list(ui: &mut Ui, live: &Measurement, store: &mut Store, st: &mut MeasurementsUi) {
    ui.spacing_mut().item_spacing.y = 12.0;

    // «Сейчас» — средние за последние 2 минуты, без сохранения.
    card(ui, st.after == After::Live, |ui| {
        ui.label(RichText::new("Сейчас").font(semibold(15.0)).color(TEXT));
        ui.label(
            RichText::new(format!("среднее за последние {}", live.window_text())).font(regular(13.0)).color(MUTED),
        );
        ui.horizontal(|ui| {
            if toggle(ui, "Стало", st.after == After::Live) {
                st.after = After::Live;
            }
        });
    });

    if let Some(err) = &store.error {
        ui.label(RichText::new(format!("⚠ {err}")).font(regular(13.0)).color(WARN));
    }
    if store.items.is_empty() {
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "Сохранённых замеров пока нет.\n\nНажмите «Сохранить замер» вверху: \
                 запомнятся средние значения каждого датчика за последние 2 минуты.",
            )
            .font(regular(14.0))
            .color(MUTED),
        );
        return;
    }

    let mut rename_done = None;

    // Новые сверху.
    for m in store.items.iter().rev() {
        let selected = st.before == Some(m.id) || st.after == After::Saved(m.id);
        card(ui, selected, |ui| {
            match &mut st.renaming {
                Some((id, text)) if *id == m.id => {
                    let resp = ui.add(TextEdit::singleline(text).font(semibold(15.0)).margin(vec2(8.0, 5.0)).desired_width(f32::INFINITY));
                    // Фокус ставим один раз: если запрашивать его каждый кадр, Enter не снимает фокус
                    // и lost_focus() никогда не срабатывает.
                    if st.focus_rename {
                        resp.request_focus();
                        // Выделить всё имя, чтобы можно было сразу набирать новое.
                        if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), resp.id) {
                            let all = egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(text.chars().count()),
                            );
                            state.cursor.set_char_range(Some(all));
                            state.store(ui.ctx(), resp.id);
                        }
                        st.focus_rename = false;
                    }
                    let enter = ui.input(|i| i.key_pressed(Key::Enter)) && (resp.has_focus() || resp.lost_focus());
                    ui.horizontal(|ui| {
                        if toggle(ui, "Готово", true) || enter {
                            rename_done = Some((m.id, text.trim().to_string()));
                        }
                        if toggle(ui, "Отмена", false) || ui.input(|i| i.key_pressed(Key::Escape)) {
                            rename_done = Some((m.id, String::new()));
                        }
                    });
                }
                _ => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        // Имя обрезается так, чтобы карандаш всегда помещался рядом.
                        ui.scope(|ui| {
                            ui.set_max_width(ui.available_width() - ICON_BTN - 4.0);
                            ui.add(Label::new(RichText::new(&m.name).font(semibold(15.0)).color(TEXT)).truncate());
                        });
                        if icon_button(ui, Glyph::Pencil).on_hover_text("Переименовать").clicked() {
                            st.renaming = Some((m.id, m.name.clone()));
                            st.focus_rename = true;
                        }
                    });
                    ui.label(
                        RichText::new(format!("{} · среднее за {}", m.taken_at_text(), m.window_text()))
                            .font(regular(13.0))
                            .color(MUTED),
                    );
                    ui.horizontal(|ui| {
                        if toggle(ui, "Было", st.before == Some(m.id)) {
                            st.before = if st.before == Some(m.id) { None } else { Some(m.id) };
                            if st.after == After::Saved(m.id) {
                                st.after = After::Live;
                            }
                        }
                        if toggle(ui, "Стало", st.after == After::Saved(m.id)) {
                            st.after = if st.after == After::Saved(m.id) { After::Live } else { After::Saved(m.id) };
                            if st.before == Some(m.id) {
                                st.before = None;
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, Glyph::Trash).on_hover_text("Удалить").clicked() {
                                st.confirm_delete = Some(m.id);
                            }
                        });
                    });
                }
            }
        });
    }

    if let Some((id, name)) = rename_done {
        if !name.is_empty() {
            if let Some(m) = store.items.iter_mut().find(|m| m.id == id) {
                m.name = name;
            }
            store.save();
        }
        st.renaming = None;
    }
}

fn card(ui: &mut Ui, selected: bool, add: impl FnOnce(&mut Ui)) {
    let border = if selected { ACCENT } else { CARD_BORDER };
    Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(if selected { 1.5_f32 } else { 1.0 }, border))
        .rounding(Rounding::same(CARD_ROUNDING))
        .inner_margin(Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            add(ui);
        });
}

/// Кнопка-переключатель: подсвечена, когда выбрана.
fn toggle(ui: &mut Ui, text: &str, on: bool) -> bool {
    let button = egui::Button::new(RichText::new(text).font(semibold(13.0)).color(TEXT))
        .min_size(vec2(58.0, 26.0))
        .fill(if on { ACCENT.gamma_multiply(0.55) } else { BUTTON });
    ui.add(button).clicked()
}

const ICON_BTN: f32 = 26.0;

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Pencil,
    Trash,
}

/// Квадратная кнопка-иконка без фона; фон и цвет появляются при наведении.
fn icon_button(ui: &mut Ui, glyph: Glyph) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ICON_BTN, ICON_BTN), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let hot = resp.hovered() || resp.has_focus();
    if hot {
        p.rect_filled(rect, Rounding::same(6.0), if resp.is_pointer_button_down_on() { BUTTON_ACTIVE } else { BUTTON_HOVER });
    }
    let color = match (glyph, hot) {
        (Glyph::Trash, true) => BAD,
        (_, true) => TEXT,
        _ => MUTED,
    };
    let stroke = Stroke::new(1.4_f32, color);
    let c = rect.center();
    match glyph {
        Glyph::Pencil => {
            // Наклонённый карандаш: корпус-полоска, остриё снизу слева, поясок у ластика.
            let d = vec2(1.0, -1.0).normalized();
            let n = vec2(1.0, 1.0).normalized() * 2.4;
            let at = |t: f32| c + d * t;
            let tip = at(-6.5);
            let shape = vec![tip, at(-3.0) - n, at(6.0) - n, at(6.0) + n, at(-3.0) + n];
            p.add(egui::Shape::closed_line(shape, stroke));
            p.line_segment([at(3.5) - n, at(3.5) + n], stroke);
        }
        Glyph::Trash => {
            let o = |x: f32, y: f32| c + vec2(x, y);
            p.line_segment([o(-6.0, -4.5), o(6.0, -4.5)], stroke);
            p.add(egui::Shape::line(vec![o(-2.0, -4.5), o(-2.0, -6.5), o(2.0, -6.5), o(2.0, -4.5)], stroke));
            p.add(egui::Shape::closed_line(vec![o(-4.5, -2.5), o(4.5, -2.5), o(3.5, 6.5), o(-3.5, 6.5)], stroke));
            p.line_segment([o(-1.4, -0.5), o(-1.2, 4.5)], stroke);
            p.line_segment([o(1.4, -0.5), o(1.2, 4.5)], stroke);
        }
    }
    resp
}

// ───────────────────────────── Сравнение ─────────────────────────────

fn comparison(ui: &mut Ui, live: &Measurement, store: &Store, st: &MeasurementsUi) {
    let Some(before) = st.before.and_then(|id| store.get(id)) else {
        ui.add_space(4.0);
        ui.label(RichText::new("Сравнение").font(semibold(20.0)).color(TEXT));
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "1. Сохраните замер до изменений (например, до чистки или замены термопасты).\n\
                 2. После изменений дайте системе ту же нагрузку и подождите пару минут.\n\
                 3. Отметьте старый замер как «Было» — справа появится разница с текущими \
                 показаниями или с другим замером, отмеченным как «Стало».",
            )
            .font(regular(14.0))
            .color(TEXT_DIM),
        );
        return;
    };
    let after = match st.after {
        After::Live => live,
        After::Saved(id) => store.get(id).unwrap_or(live),
    };
    let after_title = match st.after {
        After::Live => format!("Сейчас (за последние {})", live.window_text()),
        After::Saved(_) => format!("{} ({})", after.name, after.taken_at_text()),
    };

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Было:").font(regular(15.0)).color(MUTED));
        ui.label(RichText::new(format!("{} ({})", before.name, before.taken_at_text())).font(semibold(15.0)).color(TEXT));
        ui.add_space(12.0);
        ui.label(RichText::new("Стало:").font(regular(15.0)).color(MUTED));
        ui.label(RichText::new(after_title).font(semibold(15.0)).color(TEXT));
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Сравнивайте при одинаковой нагрузке: оба замера в простое или оба под одним и тем же тестом. \
             Учитывайте и температуру в комнате.",
        )
        .font(regular(13.0))
        .color(MUTED),
    );
    ui.add_space(12.0);

    let devices = measurements::compare(before, after);
    if devices.is_empty() {
        ui.label(RichText::new("В замерах нет данных.").color(MUTED));
    }
    for (i, d) in devices.iter().enumerate() {
        device_card(ui, i, d);
        ui.add_space(14.0);
    }
}

fn device_card(ui: &mut Ui, index: usize, d: &DeviceComparison) {
    Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, CARD_BORDER))
        .rounding(Rounding::same(CARD_ROUNDING))
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            ui.horizontal(|ui| {
                // Те же плотные зазоры, что в шапке плиток.
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                let verdict = d.hottest_delta();
                icons::draw(ui.painter(), rect, d.kind, verdict.map_or(MUTED, |v| delta_color(v)));
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.add(Label::new(RichText::new(&d.name).font(semibold(15.0)).color(TEXT)).truncate());
                    ui.label(RichText::new(d.kind.label()).font(regular(13.0)).color(MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (text, color) = match verdict {
                        Some(v) if v <= -0.5 => (format!("на {} холоднее", degrees(-v)), GOOD),
                        Some(v) if v >= 0.5 => (format!("на {} горячее", degrees(v)), BAD),
                        Some(_) => ("без изменений".to_string(), TEXT_DIM),
                        None => ("нет в одном из замеров".to_string(), MUTED),
                    };
                    ui.label(RichText::new(text).font(semibold(16.0)).color(color));
                });
            });
            ui.add_space(10.0);

            // Ширины колонок считаются от ширины карточки: таблицы разных устройств стоят ровно
            // друг под другом и не вылезают за край при узком окне.
            let (name_w, num_w) = column_widths(ui.available_width());
            Grid::new(("compare-grid", index)).num_columns(6).spacing([COL_GAP, 8.0]).show(ui, |ui| {
                for (i, h) in ["Датчик", "Было, ср.", "Было, макс.", "Стало, ср.", "Стало, макс.", "Разница"].iter().enumerate() {
                    let width = if i == 0 { name_w } else { num_w };
                    fixed(ui, width, Label::new(RichText::new(*h).font(regular(12.0)).color(MUTED)).truncate());
                }
                ui.end_row();

                for r in &d.rows {
                    fixed(ui, name_w, Label::new(RichText::new(&r.name).font(regular(14.0)).color(TEXT_DIM)).truncate());
                    for v in [
                        r.before.as_ref().map(|s| s.avg),
                        r.before.as_ref().map(|s| s.max),
                        r.after.as_ref().map(|s| s.avg),
                        r.after.as_ref().map(|s| s.max),
                    ] {
                        let text = match v {
                            Some(t) => RichText::new(degrees(t)).font(regular(14.0)).color(temp_color(t)),
                            None => RichText::new("—").color(MUTED),
                        };
                        fixed(ui, num_w, Label::new(text));
                    }
                    let text = match r.delta() {
                        Some(dt) => RichText::new(signed_degrees(dt)).font(semibold(14.0)).color(delta_color(dt)),
                        None => RichText::new("—").color(MUTED),
                    };
                    fixed(ui, num_w, Label::new(text));
                    ui.end_row();
                }
            });
        });
}

const COL_GAP: f32 = 12.0;

/// Ширины колонки «Датчик» и пяти числовых колонок под доступную ширину.
fn column_widths(available: f32) -> (f32, f32) {
    let free = (available - COL_GAP * 5.0).max(0.0);
    let num = (free / 7.0).clamp(52.0, 90.0);
    let name = (free - num * 5.0).max(80.0);
    (name, num)
}

/// Ячейка таблицы фиксированной ширины (длинное содержимое обрезается).
fn fixed(ui: &mut Ui, width: f32, label: Label) {
    ui.allocate_ui_with_layout(vec2(width, 18.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_width(width);
        ui.add(label);
    });
}

fn delta_color(d: f32) -> Color32 {
    if d <= -0.5 {
        GOOD
    } else if d >= 0.5 {
        BAD
    } else {
        TEXT_DIM
    }
}

/// `61,5°`
fn degrees(v: f32) -> String {
    format!("{v:.1}°").replace('.', ",")
}

/// `−4,2°` / `+1,0°` / `0,0°`
fn signed_degrees(v: f32) -> String {
    let v = if v.abs() < 0.05 { 0.0 } else { v };
    let sign = if v > 0.0 { "+" } else if v < 0.0 { "−" } else { "" };
    format!("{sign}{}", degrees(v.abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_degrees_with_comma_and_minus_sign() {
        assert_eq!(degrees(61.54), "61,5°");
        assert_eq!(signed_degrees(-4.2), "−4,2°");
        assert_eq!(signed_degrees(1.0), "+1,0°");
        assert_eq!(signed_degrees(-0.01), "0,0°");
    }
}
