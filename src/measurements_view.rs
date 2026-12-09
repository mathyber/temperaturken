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
    confirm_delete: Option<i64>,
}

impl Default for MeasurementsUi {
    fn default() -> Self {
        Self { before: None, after: After::Live, renaming: None, confirm_delete: None }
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
                ui.add_space(1.0);
                comparison(ui, &live, store, st);
            });
        });
    });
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

    let mut delete = None;
    let mut rename_done = None;

    // Новые сверху.
    for m in store.items.iter().rev() {
        let selected = st.before == Some(m.id) || st.after == After::Saved(m.id);
        card(ui, selected, |ui| {
            match &mut st.renaming {
                Some((id, text)) if *id == m.id => {
                    let resp = ui.add(TextEdit::singleline(text).font(semibold(15.0)).desired_width(f32::INFINITY));
                    resp.request_focus();
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.horizontal(|ui| {
                        if enter || ui.button("Готово").clicked() {
                            rename_done = Some((m.id, text.trim().to_string()));
                        }
                        if ui.button("Отмена").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            rename_done = Some((m.id, String::new()));
                        }
                    });
                }
                _ => {
                    ui.add(Label::new(RichText::new(&m.name).font(semibold(15.0)).color(TEXT)).truncate());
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
                        if st.confirm_delete == Some(m.id) {
                            if small(ui, "Удалить?", BAD).clicked() {
                                delete = Some(m.id);
                            }
                            if small(ui, "Нет", TEXT).clicked() {
                                st.confirm_delete = None;
                            }
                        } else {
                            if small(ui, "Имя", TEXT).on_hover_text("Переименовать").clicked() {
                                st.renaming = Some((m.id, m.name.clone()));
                            }
                            if small(ui, "Удалить", TEXT).clicked() {
                                st.confirm_delete = Some(m.id);
                            }
                        }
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
    if let Some(id) = delete {
        store.remove(id);
        st.confirm_delete = None;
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

/// Второстепенная кнопка той же высоты.
fn small(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).font(regular(13.0)).color(color)).min_size(vec2(0.0, 26.0)))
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

            // Фиксированные ширины колонок — чтобы таблицы разных устройств стояли ровно друг под другом.
            Grid::new(("compare-grid", index)).num_columns(6).spacing([14.0, 8.0]).min_col_width(NUM_COL_W).show(ui, |ui| {
                for (i, h) in ["Датчик", "Было, ср.", "Было, макс.", "Стало, ср.", "Стало, макс.", "Разница"].iter().enumerate() {
                    let width = if i == 0 { NAME_COL_W } else { NUM_COL_W };
                    fixed(ui, width, Label::new(RichText::new(*h).font(regular(12.0)).color(MUTED)));
                }
                ui.end_row();

                for r in &d.rows {
                    fixed(ui, NAME_COL_W, Label::new(RichText::new(&r.name).font(regular(14.0)).color(TEXT_DIM)).truncate());
                    for v in [
                        r.before.as_ref().map(|s| s.avg),
                        r.before.as_ref().map(|s| s.max),
                        r.after.as_ref().map(|s| s.avg),
                        r.after.as_ref().map(|s| s.max),
                    ] {
                        match v {
                            Some(t) => ui.label(RichText::new(degrees(t)).font(regular(14.0)).color(temp_color(t))),
                            None => ui.label(RichText::new("—").color(MUTED)),
                        };
                    }
                    match r.delta() {
                        Some(dt) => ui.label(RichText::new(signed_degrees(dt)).font(semibold(14.0)).color(delta_color(dt))),
                        None => ui.label(RichText::new("—").color(MUTED)),
                    };
                    ui.end_row();
                }
            });
        });
}

const NAME_COL_W: f32 = 170.0;
const NUM_COL_W: f32 = 82.0;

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
