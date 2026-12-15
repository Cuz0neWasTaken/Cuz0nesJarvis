//! Uncapped-FPS GPU Christmas Snow-Globe Orb & Smooth Classic HUD renderer.

use std::f32::consts::TAU;

use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke};
use rand::Rng;

use crate::ui::animations::{SmoothValue, SpringFloat};
use crate::ui::christmas_assets::{
    draw_christmas_star, draw_fairy_bulb, draw_holly_cluster, draw_ornament_cap,
};
use crate::ui::snow_engine::SnowSimulation;
use crate::ui::theme::{lerp_color, with_alpha, Palette};

pub const WAVEFORM_BARS: usize = 36;
const FAIRY_BULBS: usize = 12;

#[derive(Debug, Clone)]
struct Stardust {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    radius: f32,
    gold: bool,
}

#[derive(Debug, Clone)]
struct GlobeFlake {
    nx: f32, // normalized -1..1 inside orb
    ny: f32,
    vy: f32,
    phase: f32,
    size: f32,
}

pub struct ChristmasOrbState {
    pub time: f32,
    pub scale: SpringFloat,
    pub halo: SpringFloat,
    pub speech_energy: SmoothValue,
    pub rings: [f32; 3],
    pub scan1: f32,
    pub scan2: f32,
    pub pulses: Vec<f32>,
    pub waveform: Vec<SmoothValue>,
    stardust: Vec<Stardust>,
    globe_flakes: Vec<GlobeFlake>,
    bg_snow: SnowSimulation,
}

impl ChristmasOrbState {
    pub fn new() -> Self {
        let mut rng = rand::thread_rng();
        let mut globe_flakes = Vec::with_capacity(28);
        for _ in 0..28 {
            globe_flakes.push(GlobeFlake {
                nx: rng.gen_range(-0.85..0.85),
                ny: rng.gen_range(-0.85..0.85),
                vy: rng.gen_range(0.10..0.28),
                phase: rng.gen_range(0.0..TAU),
                size: rng.gen_range(1.1..2.4),
            });
        }
        Self {
            time: 0.0,
            scale: SpringFloat::new(1.0, 140.0, 14.0),
            halo: SpringFloat::new(62.0, 80.0, 12.0),
            speech_energy: SmoothValue::new(0.0, 9.5),
            rings: [0.0, 2.1, 4.2],
            scan1: 0.0,
            scan2: std::f32::consts::PI,
            pulses: vec![0.15, 0.55],
            waveform: (0..WAVEFORM_BARS).map(|_| SmoothValue::new(3.0, 14.0)).collect(),
            stardust: Vec::with_capacity(64),
            globe_flakes,
            bg_snow: SnowSimulation::new(65, 520.0, 520.0),
        }
    }

    pub fn trigger_burst(&mut self, cx: f32, cy: f32, radius: f32) {
        self.scale.impulse(0.65);
        self.bg_snow.trigger_vortex(cx, cy, 1.35);
        let mut rng = rand::thread_rng();
        for _ in 0..14 {
            let ang = rng.gen_range(0.0..TAU);
            let spd = rng.gen_range(55.0..135.0);
            self.stardust.push(Stardust {
                x: cx + ang.cos() * radius * 0.92,
                y: cy + ang.sin() * radius * 0.92,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd - 18.0,
                life: 1.0,
                radius: rng.gen_range(1.6..3.4),
                gold: rng.gen_bool(0.65),
            });
        }
    }

    pub fn step(
        &mut self,
        dt: f32,
        width: f32,
        height: f32,
        speaking: bool,
        muted: bool,
        audio_rms: f32,
    ) {
        let dt = dt.clamp(0.0001, 0.05);
        self.time += dt;

        self.bg_snow.step(dt, width, height, speaking);

        let energy_target = if muted {
            0.0
        } else if speaking {
            (0.55 + audio_rms * 2.2).clamp(0.55, 1.25)
        } else {
            0.12
        };
        self.speech_energy.target = energy_target;
        let energy = self.speech_energy.step(dt);

        // Smooth organic breathing + speech scale
        let breath = (self.time * 1.9).sin() * 0.012;
        self.scale.target = if muted {
            0.97 + breath * 0.3
        } else if speaking {
            1.04 + energy * 0.055 + (self.time * 7.5).sin() * 0.014
        } else {
            1.0 + breath
        };
        self.scale.step(dt);

        self.halo.target = if muted {
            28.0
        } else if speaking {
            135.0 + energy * 55.0
        } else {
            68.0 + (self.time * 1.6).sin() * 10.0
        };
        self.halo.step(dt);

        // Rotating rings & scanners
        let mul = if speaking { 2.2 } else { 1.0 };
        self.rings[0] = (self.rings[0] + 0.34 * mul * dt).rem_euclid(TAU);
        self.rings[1] = (self.rings[1] - 0.26 * mul * dt).rem_euclid(TAU);
        self.rings[2] = (self.rings[2] + 0.52 * mul * dt).rem_euclid(TAU);
        self.scan1 = (self.scan1 + 1.35 * mul * dt).rem_euclid(TAU);
        self.scan2 = (self.scan2 - 0.92 * mul * dt).rem_euclid(TAU);

        // Expanding pulse rings (0..1 normalized)
        let p_spd = if speaking { 0.48 } else { 0.22 };
        for p in &mut self.pulses {
            *p += p_spd * dt;
        }
        self.pulses.retain(|&p| p < 1.0);
        if self.pulses.len() < 3 && (self.pulses.is_empty() || *self.pulses.last().unwrap() > 0.34) {
            self.pulses.push(0.0);
        }

        // Interior snow-globe flakes
        for gf in &mut self.globe_flakes {
            gf.phase += dt * (1.2 + energy * 1.8);
            gf.nx += (gf.phase.sin() * 0.16 + if speaking { 0.25 } else { 0.0 }) * dt;
            gf.ny += gf.vy * (1.0 + energy * 0.9) * dt;
            if gf.ny > 0.88 {
                gf.ny = -0.86;
            }
            if gf.nx > 0.88 {
                gf.nx = -0.86;
            } else if gf.nx < -0.88 {
                gf.nx = 0.86;
            }
        }

        // Stardust particles on speech
        let mut rng = rand::thread_rng();
        if speaking && rng.gen::<f32>() < dt * 18.0 && self.stardust.len() < 72 {
            let cx = width * 0.5;
            let cy = height * 0.47;
            let r = width.min(height) * 0.25;
            let ang = rng.gen_range(0.0..TAU);
            let spd = rng.gen_range(35.0..95.0);
            self.stardust.push(Stardust {
                x: cx + ang.cos() * r,
                y: cy + ang.sin() * r,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd - 14.0,
                life: 1.0,
                radius: rng.gen_range(1.4..3.0),
                gold: rng.gen_bool(0.7),
            });
        }
        for sd in &mut self.stardust {
            sd.x += sd.vx * dt;
            sd.y += sd.vy * dt;
            sd.vx *= (-2.2 * dt).exp();
            sd.vy *= (-2.2 * dt).exp();
            sd.life -= dt * 1.15;
        }
        self.stardust.retain(|s| s.life > 0.0);

        // Smooth 36-bar harmonic waveform (ZERO random.randint jitter!)
        for (i, bar) in self.waveform.iter_mut().enumerate() {
            let norm = (i as f32 / (WAVEFORM_BARS - 1) as f32) * 2.0 - 1.0; // -1..1
            let bell = (-norm * norm * 2.6).exp();
            let tgt = if muted {
                2.2
            } else if speaking {
                let h1 = (self.time * 8.5 + i as f32 * 0.52).sin();
                let h2 = (self.time * 13.2 - i as f32 * 0.85).cos();
                let h3 = (self.time * 4.8 + i as f32 * 0.28).sin();
                let wave = (0.5 + 0.5 * (h1 * 0.5 + h2 * 0.3 + h3 * 0.2)).clamp(0.0, 1.0);
                3.0 + (16.5 * energy.min(1.2) * (0.28 + 0.72 * bell) * (0.35 + 0.65 * wave))
            } else {
                2.8 + 2.2 * (self.time * 2.6 + i as f32 * 0.42).sin().abs() * (0.4 + 0.6 * bell)
            };
            bar.target = tgt;
            bar.step(dt);
        }
    }

    pub fn paint(
        &self,
        p: &Painter,
        rect: Rect,
        pal: &Palette,
        assistant_name: &str,
        speaking: bool,
        muted: bool,
        hud_state: &str,
        christmas_mode: bool,
    ) {
        let w = rect.width();
        let h = rect.height();
        if w < 40.0 || h < 40.0 {
            return;
        }

        // Clip strictly to HUD canvas rect
        let p = p.with_clip_rect(rect);

        // 1. Background
        p.rect_filled(rect, 0.0, pal.bg);

        let fw = w.min(h * 0.90);
        let cx = rect.center().x;
        let cy = rect.top() + h * 0.46;
        let center = pos2(cx, cy);

        if christmas_mode {
            // Deep starry winter night sky + seamless continuous Aurora Borealis ribbons
            for band in 0..3 {
                let fb = band as f32;
                let y_base = rect.top() + h * (0.13 + fb * 0.10);
                let col = match band {
                    0 => Color32::from_rgba_unmultiplied(36, 195, 138, 22),
                    1 => Color32::from_rgba_unmultiplied(52, 160, 225, 18),
                    _ => Color32::from_rgba_unmultiplied(135, 85, 220, 14),
                };
                let steps = 40usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for s in 0..=steps {
                    let t = s as f32 / steps as f32;
                    let x = rect.left() + w * t;
                    let y = y_base
                        + (t * TAU * 1.15 + self.time * (0.42 + fb * 0.14) + fb * 1.9).sin()
                            * (16.0 + fb * 5.0);
                    pts.push(pos2(x, y));
                }
                p.add(egui::Shape::line(pts.clone(), Stroke::new(34.0 - fb * 4.0, col)));
                p.add(egui::Shape::line(
                    pts,
                    Stroke::new(14.0 - fb * 2.0, with_alpha(col, col.a().saturating_add(14))),
                ));
            }
            // Background twinkling stars
            for i in 0..22 {
                let fi = i as f32;
                let sx = rect.left() + ((fi * 97.3 + 23.0) % w.max(1.0));
                let sy = rect.top() + ((fi * 53.7 + 14.0) % (h * 0.65).max(1.0));
                let tw = (0.35 + 0.65 * (self.time * (1.8 + (fi % 3.0)) + fi).sin().abs()) * 165.0;
                p.circle_filled(
                    pos2(sx, sy),
                    1.0 + (fi % 2.0) * 0.6,
                    Color32::from_rgba_unmultiplied(240, 248, 255, tw as u8),
                );
            }
            // Background snow + drift inside HUD
            self.bg_snow.render(&p, rect, true, 0.85);
        } else {
            // Classic grid dots
            let dot_col = with_alpha(pal.pri_gho, 180);
            let mut x = rect.left() + 24.0;
            while x < rect.right() {
                let mut y = rect.top() + 24.0;
                while y < rect.bottom() {
                    p.circle_filled(pos2(x, y), 1.0, dot_col);
                    y += 42.0;
                }
                x += 42.0;
            }
        }

        let orb_r = (fw * 0.245 * self.scale.value).max(24.0);
        let halo_v = self.halo.value.clamp(10.0, 220.0);

        // 2. Soft halo glow rings
        let halo_base = if muted {
            pal.muted_c
        } else if christmas_mode {
            if speaking {
                Color32::from_rgb(255, 209, 102)
            } else {
                pal.pri
            }
        } else {
            pal.pri
        };
        for i in 0..7 {
            let frac = (i as f32 + 1.0) / 7.0;
            let r = orb_r * (1.72 - i as f32 * 0.10);
            let a = (halo_v * 0.11 * frac * frac).clamp(2.0, 24.0) as u8;
            p.circle_filled(center, r, with_alpha(halo_base, a));
        }

        // 3. Expanding pulse rings
        for &pr in &self.pulses {
            let r = orb_r + pr * fw * 0.28;
            let a = ((1.0 - pr) * 160.0).clamp(0.0, 255.0) as u8;
            p.circle_stroke(center, r, Stroke::new(1.4_f32, with_alpha(halo_base, a)));
        }

        // 4. Concentric rotating HUD rings / Holly Wreath + 12 Fairy Lights
        if christmas_mode {
            let wreath_r = fw * 0.375;
            // Evergreen wreath ring
            p.circle_stroke(
                center,
                wreath_r,
                Stroke::new(4.2_f32, Color32::from_rgba_unmultiplied(16, 110, 56, 205)),
            );
            p.circle_stroke(
                center,
                wreath_r + 2.4,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(46, 190, 106, 110)),
            );
            // Outer thin golden halo ring
            p.circle_stroke(
                center,
                fw * 0.425,
                Stroke::new(1.1_f32, with_alpha(pal.acc, 95)),
            );

            // 12 orbiting twinkling fairy lights + holly berries along wreath
            let bulb_cols = [
                Color32::from_rgb(255, 209, 102),
                Color32::from_rgb(255, 77, 94),
                Color32::from_rgb(46, 230, 138),
                Color32::from_rgb(125, 211, 252),
            ];
            for i in 0..FAIRY_BULBS {
                let ang = self.rings[0] * 0.35 + (i as f32) * (TAU / FAIRY_BULBS as f32);
                let bpos = center + vec2(ang.cos(), ang.sin()) * wreath_r;
                let tw = 0.65 + 0.55 * (self.time * 3.1 + i as f32 * 0.95).sin();
                draw_fairy_bulb(&p, bpos, (fw * 0.0085).clamp(2.4, 4.4), bulb_cols[i % 4], tw);

                // Tiny ruby holly berries midway between bulbs
                let mid_ang = ang + TAU / (FAIRY_BULBS as f32 * 2.0);
                let mpos = center + vec2(mid_ang.cos(), mid_ang.sin()) * wreath_r;
                p.circle_filled(mpos, 2.2, Color32::from_rgb(225, 36, 56));
                p.circle_filled(
                    mpos + vec2(3.5 * mid_ang.sin(), -3.5 * mid_ang.cos()),
                    1.7,
                    Color32::from_rgb(240, 60, 78),
                );
            }

            // Golden filigree & candy-cane rotating scanner arcs
            draw_arc(&p, center, fw * 0.335, self.rings[1], 1.35, 2.4, with_alpha(pal.acc, 200));
            draw_arc(
                &p,
                center,
                fw * 0.335,
                self.rings[1] + std::f32::consts::PI,
                1.35,
                2.4,
                with_alpha(pal.acc, 180),
            );
            // Candy-cane striped scanner arc
            for seg in 0..6 {
                let a0 = self.scan1 + seg as f32 * 0.16;
                let col = if seg % 2 == 0 {
                    Color32::from_rgb(245, 58, 74)
                } else {
                    Color32::from_rgb(245, 250, 255)
                };
                draw_arc(&p, center, fw * 0.305, a0, 0.12, 3.0, with_alpha(col, 215));
            }
            draw_arc(&p, center, fw * 0.305, self.scan2, 0.85, 1.8, with_alpha(pal.acc2, 165));
        } else {
            // Classic spinning cyan HUD arcs
            for (idx, &(rf, lw, span)) in [(0.40f32, 2.8f32, 1.6f32), (0.34, 2.0, 1.1), (0.29, 1.3, 0.8)]
                .iter()
                .enumerate()
            {
                let r = fw * rf;
                let a = (halo_v * (1.2 - idx as f32 * 0.2)).clamp(40.0, 240.0) as u8;
                let col = with_alpha(if muted { pal.muted_c } else { pal.pri }, a);
                draw_arc(&p, center, r, self.rings[idx], span, lw, col);
                draw_arc(
                    &p,
                    center,
                    r,
                    self.rings[idx] + std::f32::consts::PI,
                    span,
                    lw,
                    col,
                );
            }
            draw_arc(&p, center, fw * 0.43, self.scan1, 0.95, 2.2, with_alpha(pal.pri, 220));
            draw_arc(&p, center, fw * 0.43, self.scan2, 0.75, 1.6, with_alpha(pal.acc, 160));
        }

        // 5. Corner HUD brackets (+ holly clusters in Christmas mode)
        let bw = fw * 0.46;
        let bh = fw * 0.44;
        let bl = 20.0f32;
        let bcol = with_alpha(if christmas_mode { pal.acc } else { pal.pri }, 205);
        for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let corner = pos2(cx + sx * bw, cy + sy * bh);
            p.line_segment(
                [corner, pos2(corner.x - sx * bl, corner.y)],
                Stroke::new(1.8_f32, bcol),
            );
            p.line_segment(
                [corner, pos2(corner.x, corner.y - sy * bl)],
                Stroke::new(1.8_f32, bcol),
            );
            if christmas_mode && sy < 0.0 {
                draw_holly_cluster(
                    &p,
                    corner + vec2(-sx * 4.0, 4.0),
                    (fw * 0.0021).clamp(0.65, 1.05),
                    if sx < 0.0 { 0.35 } else { -0.35 },
                    235,
                );
            }
        }

        // 6. Core Orb (Christmas Snow-Globe Ornament vs Classic Cyber Orb)
        if christmas_mode {
            // Layered radial ruby/crimson glass sphere
            let core_dark = if muted {
                Color32::from_rgb(68, 12, 26)
            } else {
                Color32::from_rgb(108, 12, 24)
            };
            let core_mid = if muted {
                Color32::from_rgb(125, 22, 48)
            } else {
                Color32::from_rgb(176, 24, 42)
            };
            let core_bright = if speaking {
                Color32::from_rgb(255, 168, 92)
            } else {
                Color32::from_rgb(232, 68, 82)
            };

            let layers = 14usize;
            for i in 0..layers {
                let frac = 1.0 - (i as f32 / layers as f32);
                let r = orb_r * frac;
                let off = vec2(-orb_r * 0.22 * (1.0 - frac), -orb_r * 0.22 * (1.0 - frac));
                let col = if frac > 0.55 {
                    lerp_color(core_mid, core_dark, (frac - 0.55) / 0.45)
                } else {
                    lerp_color(core_bright, core_mid, frac / 0.55)
                };
                p.circle_filled(center + off, r, col);
            }

            // Swirling interior snow-globe glitter inside orb
            for gf in &self.globe_flakes {
                let d2 = gf.nx * gf.nx + gf.ny * gf.ny;
                if d2 < 0.84 {
                    let gp = center + vec2(gf.nx * orb_r * 0.90, gf.ny * orb_r * 0.90);
                    let tw = (120.0 + 125.0 * gf.phase.sin().abs()) as u8;
                    p.circle_filled(
                        gp,
                        gf.size,
                        Color32::from_rgba_unmultiplied(255, 250, 242, tw),
                    );
                }
            }

            // Curved glass dome specular highlight arc (top-left)
            draw_arc(
                &p,
                center,
                orb_r * 0.82,
                std::f32::consts::PI * 1.08,
                0.78,
                (orb_r * 0.07).clamp(3.0, 7.5),
                Color32::from_rgba_unmultiplied(255, 252, 250, 175),
            );
            // Subtle bottom rim bounce light
            draw_arc(
                &p,
                center,
                orb_r * 0.86,
                0.35,
                0.70,
                2.0,
                Color32::from_rgba_unmultiplied(255, 214, 120, 95),
            );

            // Golden metallic bezel ring around sphere
            p.circle_stroke(center, orb_r, Stroke::new(3.2_f32, Color32::from_rgb(240, 190, 72)));
            p.circle_stroke(
                center,
                orb_r + 2.2,
                Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(255, 234, 155, 165)),
            );

            // Gold ornament cap + Bethlehem star crowning cleanly above the orb
            let cap_w = (orb_r * 0.36).clamp(24.0, 52.0);
            let cap_h = (orb_r * 0.16).clamp(11.0, 22.0);
            let cap_y = cy - orb_r - cap_h * 0.68;
            draw_ornament_cap(&p, cx, cap_y, cap_w, cap_h);
            let star_r = (orb_r * 0.22).clamp(13.0, 28.0);
            let star_glow = if speaking { 1.25 } else { 0.85 + 0.18 * (self.time * 2.5).sin() };
            draw_christmas_star(
                &p,
                pos2(cx, cap_y - star_r * 1.28),
                star_r,
                (self.time * 0.35).sin() * 0.12,
                star_glow,
            );
        } else {
            let core_col = if muted {
                Color32::from_rgb(190, 18, 56)
            } else {
                pal.pri
            };
            for i in (1..=8).rev() {
                let frac = i as f32 / 8.0;
                let a = (halo_v * 0.85 * frac).clamp(18.0, 210.0) as u8;
                p.circle_filled(center, orb_r * frac, with_alpha(core_col, a / 3));
            }
            p.circle_stroke(center, orb_r, Stroke::new(2.0_f32, with_alpha(core_col, 220)));
        }

        // Assistant Name centered cleanly in orb with subtle dark drop shadow
        let font_sz = (orb_r * 0.22).clamp(12.0, 22.0);
        let font = FontId::monospace(font_sz);
        p.text(
            center + vec2(1.2, 1.2),
            Align2::CENTER_CENTER,
            assistant_name,
            font.clone(),
            Color32::from_rgba_unmultiplied(0, 0, 0, 190),
        );
        p.text(
            center,
            Align2::CENTER_CENTER,
            assistant_name,
            font,
            Color32::WHITE,
        );

        // 7. Stardust burst particles
        for sd in &self.stardust {
            let a = (sd.life.clamp(0.0, 1.0) * 235.0) as u8;
            let col = if sd.gold {
                Color32::from_rgba_unmultiplied(255, 224, 128, a)
            } else {
                Color32::from_rgba_unmultiplied(220, 246, 255, a)
            };
            p.circle_filled(pos2(rect.left() + sd.x, rect.top() + sd.y), sd.radius, col);
        }

        // 8. Status pill & 36-bar smooth rounded-cap waveform below orb
        let sy = (cy + fw * 0.405).min(rect.bottom() - 56.0);
        let (badge_txt, badge_col) = if muted {
            ("⊘  MUTED".to_string(), pal.muted_c)
        } else if speaking {
            ("★  SPEAKING".to_string(), pal.acc)
        } else if hud_state == "THINKING" {
            ("✦  THINKING".to_string(), pal.acc2)
        } else if hud_state == "PROCESSING" {
            ("▶  PROCESSING".to_string(), pal.acc2)
        } else if hud_state == "LISTENING" {
            (
                if christmas_mode {
                    "❄  LISTENING".to_string()
                } else {
                    "●  LISTENING".to_string()
                },
                pal.green,
            )
        } else {
            (format!("●  {hud_state}"), pal.pri)
        };

        let pill_rect = Rect::from_center_size(pos2(cx, sy), vec2(138.0, 24.0));
        p.rect_filled(pill_rect, Rounding::same(12.0), with_alpha(pal.dark, 215));
        p.rect_stroke(
            pill_rect,
            Rounding::same(12.0),
            Stroke::new(1.3_f32, with_alpha(badge_col, 210)),
        );
        p.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            badge_txt,
            FontId::monospace(11.5),
            badge_col,
        );

        // Smooth 36-bar waveform
        let wy = sy + 24.0;
        let max_wf_w = (w - 48.0).min(310.0).max(120.0);
        let step_x = max_wf_w / WAVEFORM_BARS as f32;
        let bar_w = (step_x * 0.56).clamp(2.5, 6.0);
        let wx0 = cx - max_wf_w * 0.5;

        for (i, bar) in self.waveform.iter().enumerate() {
            let hgt = bar.value.clamp(2.2, 22.0);
            let bx = wx0 + i as f32 * step_x + (step_x - bar_w) * 0.5;
            let bar_rect = Rect::from_center_size(pos2(bx + bar_w * 0.5, wy), vec2(bar_w, hgt));
            let frac = (hgt / 20.0).clamp(0.0, 1.0);
            let col = if muted {
                pal.muted_c
            } else if speaking {
                lerp_color(pal.pri, pal.acc, 0.35 + 0.65 * frac)
            } else if christmas_mode {
                lerp_color(pal.green_d, pal.green, frac)
            } else {
                lerp_color(pal.pri_dim, pal.pri, frac)
            };
            p.rect_filled(bar_rect, Rounding::same(bar_w * 0.5), col);
        }
    }
}

fn draw_arc(
    p: &Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    span_rad: f32,
    width: f32,
    color: Color32,
) {
    let steps = ((span_rad.abs() * radius / 7.0) as usize).clamp(8, 48);
    let mut prev = center + vec2(start_rad.cos(), start_rad.sin()) * radius;
    for i in 1..=steps {
        let a = start_rad + span_rad * (i as f32 / steps as f32);
        let cur = center + vec2(a.cos(), a.sin()) * radius;
        p.line_segment([prev, cur], Stroke::new(width, color));
        prev = cur;
    }
}
