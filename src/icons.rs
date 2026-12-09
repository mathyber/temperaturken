//! Векторные иконки устройств, рисуются прямо painter'ом — без файлов-ресурсов.

use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Stroke};

use crate::model::DeviceKind;

pub fn draw(p: &Painter, rect: Rect, kind: DeviceKind, color: Color32) {
    p.rect_filled(rect, 10.0, color.gamma_multiply(0.16));
    let r = rect.shrink(rect.width() * 0.2);
    let s = Stroke::new(1.8_f32, color);

    match kind {
        DeviceKind::Cpu => cpu(p, r, s, color),
        DeviceKind::Gpu => gpu(p, r, s, color),
        DeviceKind::Motherboard => motherboard(p, r, s, color),
        DeviceKind::Memory => memory(p, r, s, color),
        DeviceKind::Storage => storage(p, r, s, color),
        DeviceKind::Battery => battery(p, r, s, color),
        DeviceKind::Other => thermometer(p, r, s, color),
    }
}

fn cpu(p: &Painter, r: Rect, s: Stroke, c: Color32) {
    let body = r.shrink(r.width() * 0.17);
    p.rect_stroke(body, 3.0, s);
    p.rect_filled(body.shrink(body.width() * 0.26), 2.0, c);

    let pin = r.width() * 0.17;
    for i in 0..4 {
        let t = (i as f32 + 0.5) / 4.0;
        let x = lerp(body.left() + 3.0, body.right() - 3.0, t);
        let y = lerp(body.top() + 3.0, body.bottom() - 3.0, t);
        p.line_segment([pos2(x, body.top()), pos2(x, body.top() - pin)], s);
        p.line_segment([pos2(x, body.bottom()), pos2(x, body.bottom() + pin)], s);
        p.line_segment([pos2(body.left(), y), pos2(body.left() - pin, y)], s);
        p.line_segment([pos2(body.right(), y), pos2(body.right() + pin, y)], s);
    }
}

fn gpu(p: &Painter, r: Rect, s: Stroke, c: Color32) {
    // Плата
    let body = Rect::from_min_max(
        pos2(r.left() + r.width() * 0.1, r.top() + r.height() * 0.18),
        pos2(r.right(), r.bottom() - r.height() * 0.2),
    );
    p.rect_stroke(body, 3.0, s);
    // Планка крепления
    p.line_segment(
        [pos2(r.left(), body.top() - 2.0), pos2(r.left(), r.bottom())],
        s,
    );
    p.line_segment([pos2(r.left(), body.top()), pos2(body.left(), body.top())], s);
    // PCIe-разъём
    let slot = Rect::from_min_max(
        pos2(body.left() + body.width() * 0.25, body.bottom()),
        pos2(body.left() + body.width() * 0.75, body.bottom() + r.height() * 0.12),
    );
    p.rect_filled(slot, 1.0, c);
    // Два вентилятора
    let radius = body.height() * 0.32;
    for k in [0.3, 0.72] {
        let center = pos2(lerp(body.left(), body.right(), k), body.center().y);
        p.circle_stroke(center, radius, s);
        p.circle_filled(center, radius * 0.28, c);
        for a in 0..3 {
            let ang = a as f32 * std::f32::consts::TAU / 3.0 + 0.4;
            let dir = vec2(ang.cos(), ang.sin());
            p.line_segment(
                [center + dir * radius * 0.3, center + dir * radius * 0.85],
                Stroke::new(1.2_f32, c),
            );
        }
    }
}

fn motherboard(p: &Painter, r: Rect, s: Stroke, c: Color32) {
    p.rect_stroke(r, 3.0, s);
    let w = r.width();
    let h = r.height();
    // Сокет
    let socket = Rect::from_min_size(r.min + vec2(w * 0.14, h * 0.14), vec2(w * 0.34, h * 0.34));
    p.rect_stroke(socket, 2.0, s);
    p.rect_filled(socket.shrink(socket.width() * 0.28), 1.0, c);
    // Слоты памяти
    for k in [0.66, 0.8] {
        let x = r.left() + w * k;
        p.line_segment([pos2(x, r.top() + h * 0.14), pos2(x, r.top() + h * 0.5)], s);
    }
    // PCIe-слоты
    for k in [0.66, 0.82] {
        let y = r.top() + h * k;
        p.line_segment([pos2(r.left() + w * 0.14, y), pos2(r.right() - w * 0.24, y)], s);
    }
}

fn memory(p: &Painter, r: Rect, s: Stroke, c: Color32) {
    let body = Rect::from_center_size(r.center(), vec2(r.width(), r.height() * 0.5));
    p.rect_stroke(body, 2.0, s);
    let chip_w = body.width() * 0.16;
    for i in 0..4 {
        let x = body.left() + body.width() * (0.1 + i as f32 * 0.21);
        let chip = Rect::from_min_size(
            pos2(x, body.top() + body.height() * 0.2),
            vec2(chip_w, body.height() * 0.38),
        );
        p.rect_filled(chip, 1.0, c);
    }
    // Контакты с ключом
    let y0 = body.bottom();
    let y1 = body.bottom() + r.height() * 0.13;
    let n = 9;
    for i in 0..n {
        if i == 5 {
            continue;
        }
        let x = lerp(body.left() + 3.0, body.right() - 3.0, i as f32 / (n - 1) as f32);
        p.line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(1.4_f32, c));
    }
}

fn storage(p: &Painter, r: Rect, s: Stroke, c: Color32) {
    let body = Rect::from_center_size(r.center(), vec2(r.width() * 0.8, r.height()));
    p.rect_stroke(body, 4.0, s);
    let center = pos2(body.center().x, body.top() + body.height() * 0.42);
    let radius = body.width() * 0.33;
    p.circle_stroke(center, radius, s);
    p.circle_filled(center, radius * 0.22, c);
    // Головка
    let pivot = pos2(body.right() - body.width() * 0.16, body.bottom() - body.height() * 0.14);
    p.circle_filled(pivot, 2.4, c);
    p.line_segment([pivot, center + vec2(radius * 0.45, radius * 0.35)], s);
}

fn battery(p: &Painter, r: Rect, s: Stroke, c: Color32) {
    let body = Rect::from_min_max(
        pos2(r.left(), r.top() + r.height() * 0.25),
        pos2(r.right() - r.width() * 0.1, r.bottom() - r.height() * 0.25),
    );
    p.rect_stroke(body, 3.0, s);
    let nub = Rect::from_min_max(
        pos2(body.right(), body.center().y - body.height() * 0.2),
        pos2(r.right(), body.center().y + body.height() * 0.2),
    );
    p.rect_filled(nub, 1.0, c);
    let fill = body.shrink(3.5);
    p.rect_filled(
        Rect::from_min_max(fill.min, pos2(lerp(fill.left(), fill.right(), 0.6), fill.bottom())),
        1.5,
        c,
    );
}

fn thermometer(p: &Painter, r: Rect, s: Stroke, c: Color32) {
    let bulb_r = r.width() * 0.18;
    let bulb = pos2(r.center().x, r.bottom() - bulb_r);
    let stem_w = bulb_r * 0.9;
    let stem = Rect::from_min_max(
        pos2(bulb.x - stem_w / 2.0, r.top()),
        pos2(bulb.x + stem_w / 2.0, bulb.y),
    );
    p.rect_stroke(stem, stem_w / 2.0, s);
    p.circle_filled(bulb, bulb_r, c);
    p.line_segment([bulb, Pos2::new(bulb.x, r.top() + r.height() * 0.35)], Stroke::new(3.0_f32, c));
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
