//! Classic `ui.py` JARVIS palette + HSV HueWheel live accent retheming,
//! Christmas Theme mode toggle, Lock-In full-red palette, and smooth RGB interpolation.

use egui::Color32;

pub const DEFAULT_UI_COLOR: &str = "#00d4ff";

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
        id: "classic_jarvis",
        name: "Classic JARVIS",
        badge: "◈",
        is_christmas: false,
        preview: Color32::from_rgb(0x00, 0xd4, 0xff),
        accent: Color32::from_rgb(0xff, 0x6b, 0x00),
    },
    PresetMeta {
        id: "christmas",
        name: "Christmas Theme",
        badge: "❄",
        is_christmas: true,
        preview: Color32::from_rgb(0x00, 0xd4, 0xff),
        accent: Color32::from_rgb(0xff, 0xd1, 0x66),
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
    matches!(
        id,
        "christmas" | "north_pole" | "evergreen_frost" | "winter_wonderland"
    )
}

pub fn classic_jarvis_palette() -> Palette {
    Palette {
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
    }
}

pub fn preset_palette(id: &str) -> Palette {
    let _ = id;
    classic_jarvis_palette()
}

impl Palette {
    /// Hue-shift all 15 `ui.py` `_HUE_LINKED` colors from the Classic JARVIS palette
    /// while keeping status colors (`acc`, `acc2`, `green`, `green_d`, `red`, `muted_c`) intact.
    pub fn with_custom_accent(&self, accent: Color32) -> Self {
        let base = classic_jarvis_palette();
        let (base_h, _, _) = rgb_to_hsv(base.pri);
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
        out.bg = shift(base.bg);
        out.panel = shift(base.panel);
        out.panel2 = shift(base.panel2);
        out.border = shift(base.border);
        out.border_b = shift(base.border_b);
        out.border_a = shift(base.border_a);
        out.pri = accent;
        out.pri_dim = shift(base.pri_dim);
        out.pri_gho = shift(base.pri_gho);
        out.text = shift(base.text);
        out.text_dim = shift(base.text_dim);
        out.text_med = shift(base.text_med);
        out.white = shift(base.white);
        out.dark = shift(base.dark);
        out.bar_bg = shift(base.bar_bg);
        out
    }

    /// Full dramatic red Lock-In Mode palette.
    pub fn lock_in_red() -> Self {
        Self {
            bg: Color32::from_rgb(0x0f, 0x00, 0x02),
            panel: Color32::from_rgb(0x1a, 0x00, 0x04),
            panel2: Color32::from_rgb(0x24, 0x01, 0x07),
            border: Color32::from_rgb(0x6e, 0x08, 0x14),
            border_b: Color32::from_rgb(0xc4, 0x12, 0x26),
            border_a: Color32::from_rgb(0x8c, 0x0b, 0x1a),
            pri: Color32::from_rgb(0xff, 0x1a, 0x2b),
            pri_dim: Color32::from_rgb(0xb8, 0x0f, 0x1e),
            pri_gho: Color32::from_rgb(0x3d, 0x04, 0x0a),
            acc: Color32::from_rgb(0xff, 0x2e, 0x3b),
            acc2: Color32::from_rgb(0xff, 0x55, 0x60),
            green: Color32::from_rgb(0xff, 0x2a, 0x38),
            green_d: Color32::from_rgb(0xb8, 0x11, 0x1e),
            red: Color32::from_rgb(0xff, 0x00, 0x19),
            muted_c: Color32::from_rgb(0xff, 0x33, 0x44),
            text: Color32::from_rgb(0xff, 0xb3, 0xba),
            text_dim: Color32::from_rgb(0xa8, 0x40, 0x4a),
            text_med: Color32::from_rgb(0xe0, 0x6c, 0x77),
            white: Color32::from_rgb(0xff, 0xe6, 0xe9),
            dark: Color32::from_rgb(0x14, 0x00, 0x03),
            bar_bg: Color32::from_rgb(0x2a, 0x02, 0x08),
        }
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
