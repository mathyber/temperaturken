use eframe::egui::{Color32, FontId};

pub const BG: Color32 = Color32::from_rgb(0x00, 0x01, 0x2b);
/// Чуть светлее фона — подложка графиков и полос.
pub const BG_RAISED: Color32 = Color32::from_rgb(0x08, 0x09, 0x3c);
pub const BORDER: Color32 = Color32::from_rgb(0x7f, 0x7f, 0x7f);
pub const TRACK: Color32 = Color32::from_rgb(0x1a, 0x1b, 0x4f);
pub const TEXT: Color32 = Color32::WHITE;
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xc4, 0xc5, 0xd8);
pub const MUTED: Color32 = Color32::from_rgb(0x86, 0x86, 0x96);
pub const WARN: Color32 = Color32::from_rgb(0xff, 0xb3, 0x47);
pub const CLOSE_HOVER: Color32 = Color32::from_rgb(0xc4, 0x2b, 0x1c);

pub const BORDER_W: f32 = 4.0;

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
