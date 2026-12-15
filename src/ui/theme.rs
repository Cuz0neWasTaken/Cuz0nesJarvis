//! Complete 4-preset Holiday Theme system matching `theme/christmas_theme.py`
//! with HSV HueWheel live accent retheming and smooth RGB color interpolation.

use egui::Color32;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub panel2: Color32,
    pub border: Color32,
    pub border_b: Color32,
    pub border_a: Color32,
    pub pri: Color32,
    pub pri_dim: Color32,
    pub pri_gho: Color32,
    pub acc: Color32,
    pub acc2: Color32,
    pub green: Color32,
    pub green_d: Color32,
    pub red: Color32,
    pub muted_c: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_med: Color32,
    pub white: Color32,
    pub dark: Color32,
    pub bar_bg: Color32,
}

#[derive(Debug, Clone, Copy)]
pub struct PresetMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub badge: &'static str,
    pub is_christmas: bool,
    pub preview: Color32,
    pub accent: Color32,
}

pub const PRESETS: &[PresetMeta] = &[
    PresetMeta {
        id: "north_pole",
        name: "North Pole",
        badge: "❄",
        is_christmas: true,
        preview: Color32::from_rgb(0xff, 0x4d, 0x5e),
        accent: Color32::from_rgb(0xff, 0xd1, 0x66),
    },
    PresetMeta {
        id: "evergreen_frost",
        name: "Evergreen",
        badge: "★",
        is_christmas: true,
        preview: Color32::from_rgb(0x5c, 0xe1, 0xe6),
        accent: Color32::from_rgb(0x22, 0xc5, 0x5e),
    },
    PresetMeta {
        id: "winter_wonderland",
        name: "Wonderland",
        badge: "✦",
        is_christmas: true,
        preview: Color32::from_rgb(0x7d, 0xd3, 0xfc),
        accent: Color32::from_rgb(0xfc, 0xd3, 0x4d),
    },
    PresetMeta {
        id: "classic_jarvis",
        name: "Classic",
        badge: "◈",
        is_christmas: false,
        preview: Color32::from_rgb(0x00, 0xd4, 0xff),
        accent: Color32::from_rgb(0xff, 0x6b, 0x00),
    },
];

pub fn hex_rgb(hex: &str) -> Option<Color32> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

pub fn color_to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn rgb_to_hsv(c: Color32) -> (f32, f32, f32) {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() < 1e-6 {
        (((b - r) / d) + 2.0) / 6.0
    } else {
        (((r - g) / d) + 4.0) / 6.0
    };
    let s = if max < 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let h = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color32::from_rgb(
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}

pub fn is_christmas_preset(id: &str) -> bool {
    id != "classic_jarvis"
}

pub fn preset_palette(id: &str) -> Palette {
    match id {
        "evergreen_frost" => Palette {
            bg: Color32::from_rgb(0x04, 0x0e, 0x0d),
            panel: Color32::from_rgb(0x07, 0x18, 0x16),
            panel2: Color32::from_rgb(0x0a, 0x22, 0x1f),
            border: Color32::from_rgb(0x16, 0x4b, 0x44),
            border_b: Color32::from_rgb(0x28, 0x7c, 0x70),
            border_a: Color32::from_rgb(0x1d, 0x5c, 0x54),
            pri: Color32::from_rgb(0x5c, 0xe1, 0xe6),
            pri_dim: Color32::from_rgb(0x26, 0x85, 0x8b),
            pri_gho: Color32::from_rgb(0x0c, 0x2f, 0x33),
            acc: Color32::from_rgb(0xff, 0xd1, 0x66),
            acc2: Color32::from_rgb(0xff, 0xe6, 0x99),
            green: Color32::from_rgb(0x22, 0xc5, 0x5e),
            green_d: Color32::from_rgb(0x15, 0x80, 0x3d),
            red: Color32::from_rgb(0xff, 0x4d, 0x5e),
            muted_c: Color32::from_rgb(0xff, 0x5c, 0x7c),
            text: Color32::from_rgb(0xe8, 0xfc, 0xff),
            text_dim: Color32::from_rgb(0x5f, 0x9f, 0x9a),
            text_med: Color32::from_rgb(0x95, 0xd4, 0xd0),
            white: Color32::WHITE,
            dark: Color32::from_rgb(0x03, 0x0b, 0x0a),
            bar_bg: Color32::from_rgb(0x0a, 0x24, 0x20),
        },
        "winter_wonderland" => Palette {
            bg: Color32::from_rgb(0x04, 0x09, 0x14),
            panel: Color32::from_rgb(0x08, 0x11, 0x24),
            panel2: Color32::from_rgb(0x0c, 0x19, 0x33),
            border: Color32::from_rgb(0x1c, 0x3b, 0x66),
            border_b: Color32::from_rgb(0x32, 0x64, 0xa8),
            border_a: Color32::from_rgb(0x24, 0x4b, 0x80),
            pri: Color32::from_rgb(0x7d, 0xd3, 0xfc),
            pri_dim: Color32::from_rgb(0x38, 0x84, 0xb8),
            pri_gho: Color32::from_rgb(0x10, 0x28, 0x4a),
            acc: Color32::from_rgb(0xfc, 0xd3, 0x4d),
            acc2: Color32::from_rgb(0xfe, 0xf0, 0x8a),
            green: Color32::from_rgb(0x34, 0xd3, 0x99),
            green_d: Color32::from_rgb(0x10, 0xb9, 0x81),
            red: Color32::from_rgb(0xf8, 0x71, 0x71),
            muted_c: Color32::from_rgb(0xfb, 0x71, 0x85),
            text: Color32::from_rgb(0xf0, 0xf9, 0xff),
            text_dim: Color32::from_rgb(0x6c, 0x94, 0xc2),
            text_med: Color32::from_rgb(0xa5, 0xc8, 0xeb),
            white: Color32::WHITE,
            dark: Color32::from_rgb(0x03, 0x07, 0x10),
            bar_bg: Color32::from_rgb(0x0b, 0x1b, 0x38),
        },
        "classic_jarvis" => Palette {
            bg: Color32::from_rgb(0x00, 0x06, 0x0a),
            panel: Color32::from_rgb(0x01, 0x0d, 0x14),
            panel2: Color32::from_rgb(0x01, 0x0f, 0x18),
            border: Color32::from_rgb(0x0d, 0x33, 0x47),
            border_b: Color32::from_rgb(0x1a, 0x5c, 0x7a),
            border_a: Color32::from_rgb(0x0f, 0x40, 0x60),
            pri: Color32::from_rgb(0x00, 0xd4, 0xff),
            pri_dim: Color32::from_rgb(0x00, 0x7a, 0x99),
            pri_gho: Color32::from_rgb(0x00, 0x1f, 0x2e),
            acc: Color32::from_rgb(0xff, 0x6b, 0x00),
            acc2: Color32::from_rgb(0xff, 0xcc, 0x00),
            green: Color32::from_rgb(0x00, 0xff, 0x88),
            green_d: Color32::from_rgb(0x00, 0xaa, 0x55),
            red: Color32::from_rgb(0xff, 0x33, 0x55),
            muted_c: Color32::from_rgb(0xff, 0x33, 0x66),
            text: Color32::from_rgb(0x8f, 0xfc, 0xff),
            text_dim: Color32::from_rgb(0x3a, 0x8a, 0x9a),
            text_med: Color32::from_rgb(0x5a, 0xb8, 0xcc),
            white: Color32::from_rgb(0xd8, 0xf8, 0xff),
            dark: Color32::from_rgb(0x00, 0x0d, 0x14),
            bar_bg: Color32::from_rgb(0x01, 0x15, 0x20),
        },
        // Default: "north_pole"
        _ => Palette {
            bg: Color32::from_rgb(0x05, 0x0c, 0x0a),
            panel: Color32::from_rgb(0x08, 0x14, 0x10),
            panel2: Color32::from_rgb(0x0c, 0x1d, 0x18),
            border: Color32::from_rgb(0x1a, 0x45, 0x38),
            border_b: Color32::from_rgb(0x2b, 0x6e, 0x59),
            border_a: Color32::from_rgb(0x20, 0x54, 0x44),
            pri: Color32::from_rgb(0xff, 0x4d, 0x5e),
            pri_dim: Color32::from_rgb(0xa8, 0x28, 0x38),
            pri_gho: Color32::from_rgb(0x2a, 0x0b, 0x12),
            acc: Color32::from_rgb(0xff, 0xd1, 0x66),
            acc2: Color32::from_rgb(0xff, 0xe6, 0x99),
            green: Color32::from_rgb(0x2e, 0xe6, 0x8a),
            green_d: Color32::from_rgb(0x19, 0x9e, 0x5b),
            red: Color32::from_rgb(0xff, 0x38, 0x55),
            muted_c: Color32::from_rgb(0xff, 0x5c, 0x7c),
            text: Color32::from_rgb(0xed, 0xf9, 0xff),
            text_dim: Color32::from_rgb(0x6f, 0xa3, 0x9a),
            text_med: Color32::from_rgb(0x9f, 0xd4, 0xc8),
            white: Color32::WHITE,
            dark: Color32::from_rgb(0x04, 0x0a, 0x08),
            bar_bg: Color32::from_rgb(0x0d, 0x22, 0x1c),
        },
    }
}

impl Palette {
    /// Hue-shift primary accent while keeping status colors intact.
    pub fn with_custom_accent(&self, accent: Color32) -> Self {
        let (base_h, _, _) = rgb_to_hsv(self.pri);
        let (acc_h, acc_s, _) = rgb_to_hsv(accent);
        let dh = acc_h - base_h;
        let grey = acc_s < 0.08;
        let shift = |c: Color32| {
            let (h, mut s, v) = rgb_to_hsv(c);
            if grey {
                s *= 0.15;
            }
            hsv_to_rgb((h + dh).rem_euclid(1.0), s, v)
        };
        let mut out = *self;
        out.pri = accent;
        out.pri_dim = shift(self.pri_dim);
        out.pri_gho = shift(self.pri_gho);
        out.border = shift(self.border);
        out.border_b = shift(self.border_b);
        out.border_a = shift(self.border_a);
        out
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            bg: lerp_color(self.bg, other.bg, t),
            panel: lerp_color(self.panel, other.panel, t),
            panel2: lerp_color(self.panel2, other.panel2, t),
            border: lerp_color(self.border, other.border, t),
            border_b: lerp_color(self.border_b, other.border_b, t),
            border_a: lerp_color(self.border_a, other.border_a, t),
            pri: lerp_color(self.pri, other.pri, t),
            pri_dim: lerp_color(self.pri_dim, other.pri_dim, t),
            pri_gho: lerp_color(self.pri_gho, other.pri_gho, t),
            acc: lerp_color(self.acc, other.acc, t),
            acc2: lerp_color(self.acc2, other.acc2, t),
            green: lerp_color(self.green, other.green, t),
            green_d: lerp_color(self.green_d, other.green_d, t),
            red: lerp_color(self.red, other.red, t),
            muted_c: lerp_color(self.muted_c, other.muted_c, t),
            text: lerp_color(self.text, other.text, t),
            text_dim: lerp_color(self.text_dim, other.text_dim, t),
            text_med: lerp_color(self.text_med, other.text_med, t),
            white: lerp_color(self.white, other.white, t),
            dark: lerp_color(self.dark, other.dark, t),
            bar_bg: lerp_color(self.bar_bg, other.bar_bg, t),
        }
    }
}
