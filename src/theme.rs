use eframe::egui::Color32;

pub const BG: Color32 = Color32::from_rgb(0x0f, 0x11, 0x15);
pub const TILE: Color32 = Color32::from_rgb(0x18, 0x1b, 0x22);
pub const TILE_BORDER: Color32 = Color32::from_rgb(0x26, 0x2a, 0x33);
pub const TRACK: Color32 = Color32::from_rgb(0x24, 0x28, 0x31);
pub const TEXT: Color32 = Color32::from_rgb(0xe8, 0xea, 0xee);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xb4, 0xb9, 0xc4);
pub const MUTED: Color32 = Color32::from_rgb(0x74, 0x7b, 0x89);
pub const ACCENT: Color32 = Color32::from_rgb(0x5b, 0x9c, 0xff);

/// Опорные точки шкалы: холодно -> горячо.
const STOPS: [(f32, [u8; 3]); 5] = [
    (25.0, [0x4c, 0xc9, 0xf0]),
    (45.0, [0x3d, 0xdc, 0x97]),
    (65.0, [0xf5, 0xd5, 0x47]),
    (80.0, [0xff, 0x9f, 0x43]),
    (92.0, [0xff, 0x4d, 0x4d]),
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
