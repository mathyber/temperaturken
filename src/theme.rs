use eframe::egui::{Color32, FontId};

pub const BG: Color32 = Color32::from_rgb(0x00, 0x01, 0x2b);
/// Карточки (плитки, строка состояния) — чуть светлее фона.
pub const CARD: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x40);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x1e, 0x20, 0x5e);
/// Подложка графика внутри карточки — темнее карточки.
pub const INSET: Color32 = Color32::from_rgb(0x05, 0x06, 0x31);
pub const TRACK: Color32 = Color32::from_rgb(0x1c, 0x1e, 0x58);
pub const BUTTON: Color32 = Color32::from_rgb(0x24, 0x27, 0x74);
pub const BUTTON_HOVER: Color32 = Color32::from_rgb(0x30, 0x34, 0x93);
pub const BUTTON_ACTIVE: Color32 = Color32::from_rgb(0x3b, 0x40, 0xad);
pub const CARD_ROUNDING: f32 = 12.0;
pub const TEXT: Color32 = Color32::WHITE;
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xc4, 0xc5, 0xd8);
pub const MUTED: Color32 = Color32::from_rgb(0x86, 0x86, 0x96);
pub const WARN: Color32 = Color32::from_rgb(0xff, 0xb3, 0x47);
/// Стало холоднее / теплее (сравнение замеров).
pub const GOOD: Color32 = Color32::from_rgb(0x3d, 0xdc, 0x97);
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x6b, 0x5b);
pub const ACCENT: Color32 = Color32::from_rgb(0x6c, 0x8c, 0xff);
pub const CLOSE_HOVER: Color32 = Color32::from_rgb(0xc4, 0x2b, 0x1c);
pub const CLOSE_ACTIVE: Color32 = Color32::from_rgb(0x94, 0x23, 0x18);

/// Акцентный текст (заголовки, цифры). Отдельного жирного начертания во встроенном шрифте нет.
pub fn semibold(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Опорные точки шкалы: холодно -> горячо.
const STOPS: [(f32, [u8; 3]); 5] = [
    (25.0, [0x4c, 0xc9, 0xf0]),
    (45.0, [0x3d, 0xdc, 0x97]),
    (65.0, [0xf5, 0xd5, 0x47]),
    (80.0, [0xff, 0x9f, 0x43]),
    (92.0, [0xf0, 0x1e, 0x32]),
];

pub fn temp_color(t: f32) -> Color32 {
    let (first_t, first_c) = STOPS[0];
    if t <= first_t {
        return rgb(first_c);
    }
    for pair in STOPS.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if t <= t1 {
            let k = (t - t0) / (t1 - t0);
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
            return Color32::from_rgb(mix(c0[0], c1[0]), mix(c0[1], c1[1]), mix(c0[2], c1[2]));
        }
    }
    rgb(STOPS[STOPS.len() - 1].1)
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
