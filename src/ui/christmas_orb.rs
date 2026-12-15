//! Uncapped-FPS GPU renderer matching `ui.py` `HudCanvas` 1:1
//! — grid dots, 10 halo glow rings, expanding pulse rings, 3 spinning arc rings,
//! 2 counter-rotating scanner arcs, 36 radial ticks, crosshair, 4 corner brackets,
//! 8-layer glowing core orb, assistant name, status label, and 36-bar waveform.
//! When `christmas_mode == true`, layers snowdrift & corner crystalline snowflakes
//! directly around the exact `ui.py` HUD elements without replacing any classic element!

use std::f32::consts::TAU;

use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke};
use rand::Rng;

use crate::ui::animations::{SmoothValue, SpringFloat};
use crate::ui::christmas_assets::draw_snowflake;
use crate::ui::snow_engine::SnowSimulation;
use crate::ui::theme::{lerp_color, with_alpha, Palette};

pub const WAVEFORM_BARS: usize = 36;

#[derive(Debug, Clone)]
struct Stardust {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    radius: f32,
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
    bg_snow: SnowSimulation,
}

impl ChristmasOrbState {
    pub fn new() -> Self {
        Self {
            time: 0.0,
            scale: SpringFloat::new(1.0, 140.0, 14.0),
            halo: SpringFloat::new(58.0, 80.0, 12.0),
            speech_energy: SmoothValue::new(0.0, 9.5),
            rings: [0.0, 120.0_f32.to_radians(), 240.0_f32.to_radians()],
            scan1: 0.0,
            scan2: std::f32::consts::PI,
            pulses: vec![0.0, 0.35, 0.70],
            waveform: (0..WAVEFORM_BARS).map(|_| SmoothValue::new(3.0, 14.0)).collect(),
            stardust: Vec::with_capacity(64),
            bg_snow: SnowSimulation::new(55, 520.0, 520.0),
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
                radius: rng.gen_range(1.6..3.0),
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

        // Smooth target scale & halo matching ui.py _step
        if muted {
            self.scale.target = 1.0;
            self.halo.target = 22.0;
        } else if speaking {
            let wobble = (self.time * 7.5).sin() * 0.032 + 0.08 * energy.min(1.0);
            self.scale.target = 1.05 + wobble;
            self.halo.target = 152.0 + 36.0 * (self.time * 6.0).sin().abs();
        } else {
            self.scale.target = 1.0 + 0.006 * (self.time * 2.0).sin();
            self.halo.target = 56.0 + 10.0 * (self.time * 1.4).sin();
        }
        self.scale.step(dt);
        self.halo.step(dt);

        // Spin ring speeds matching ui.py line 407 [1.3, -0.9, 2.0] / [0.55, -0.35, 0.9] deg/tick at 60Hz
        let ring_speeds = if speaking {
            [1.36f32, -0.94, 2.09]
        } else {
            [0.58f32, -0.37, 0.94]
        };
        for i in 0..3 {
            self.rings[i] = (self.rings[i] + ring_speeds[i] * dt).rem_euclid(TAU);
        }
        self.scan1 = (self.scan1 + (if speaking { 3.1 } else { 1.36 }) * dt).rem_euclid(TAU);
        self.scan2 = (self.scan2 - (if speaking { 2.1 } else { 0.78 }) * dt).rem_euclid(TAU);

        // Expanding pulse rings (0.0 -> 1.0 normalized to fw * 0.74)
        let p_spd = if speaking { 0.72 } else { 0.34 };
        for p in &mut self.pulses {
            *p += p_spd * dt;
        }
        self.pulses.retain(|&p| p < 1.0);
        if self.pulses.len() < 3
            && (self.pulses.is_empty()
                || self.pulses.last().copied().unwrap_or(1.0) > if speaking { 0.28 } else { 0.42 })
        {
            self.pulses.push(0.0);
        }

        // Speaking particles matching ui.py lines 421-433
        if speaking && self.stardust.len() < 56 {
            let mut rng = rand::thread_rng();
            if rng.gen::<f32>() < (16.0 * dt).min(0.6) {
                let fw = width.min(height * 0.90);
                let cx = width * 0.5;
                let cy = height * 0.45;
                let r_s = fw * 0.28;
                let ang = rng.gen_range(0.0..TAU);
                let spd = rng.gen_range(54.0..144.0);
                self.stardust.push(Stardust {
                    x: cx + ang.cos() * r_s,
                    y: cy + ang.sin() * r_s,
                    vx: ang.cos() * spd,
                    vy: ang.sin() * spd - 24.0,
                    life: 1.0,
                    radius: 2.5,
                });
            }
        }
        for sd in &mut self.stardust {
            sd.x += sd.vx * dt;
            sd.y += sd.vy * dt;
            let damp = 0.16f32.powf(dt);
            sd.vx *= damp;
            sd.vy *= damp;
            sd.life -= 1.65 * dt;
        }
        self.stardust.retain(|s| s.life > 0.0);

        // 36-bar waveform matching ui.py lines 584-596 smoothed at uncapped FPS
        for (i, bar) in self.waveform.iter_mut().enumerate() {
            let fi = i as f32 / (WAVEFORM_BARS - 1) as f32;
            let bell = (1.0 - (fi - 0.5).abs() * 1.45).clamp(0.15, 1.0);
            let tgt = if muted {
                2.0
            } else if speaking {
                let h1 = (self.time * 8.8 + i as f32 * 0.52).sin();
                let h2 = (self.time * 13.4 - i as f32 * 0.85).cos();
                let h3 = (self.time * 5.0 + i as f32 * 0.28).sin();
                let wave = (0.5 + 0.5 * (h1 * 0.5 + h2 * 0.3 + h3 * 0.2)).clamp(0.0, 1.0);
                3.0 + (17.0 * energy.min(1.2) * (0.3 + 0.7 * bell) * (0.35 + 0.65 * wave))
            } else {
                3.0 + 2.0 * (self.time * 5.4 + i as f32 * 0.6).sin()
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
        lock_in_mode: bool,
    ) {
        let w = rect.width();
        let h = rect.height();
        if w < 40.0 || h < 40.0 {
            return;
        }

        let p = p.with_clip_rect(rect);

        // 1. Background fill
        p.rect_filled(rect, 0.0, pal.bg);

        // 2. Classic `ui.py` 48px grid dots
        let dot_col = pal.pri_gho;
        let mut x = rect.left();
        while x < rect.right() {
            let mut y = rect.top();
            while y < rect.bottom() {
                p.circle_filled(pos2(x, y), 1.0, dot_col);
                y += 48.0;
            }
            x += 48.0;
        }

        // Optional Christmas HUD backdrop: falling HUD snow + bottom snowdrift mound
        // layered gently around the classic HUD without replacing a single element!
        if christmas_mode {
            self.bg_snow.render(&p, rect, true, 0.72);
        }

        let fw = w.min(h * 0.88);
        let cx = rect.center().x;
        let cy = rect.top() + h * 0.44;
        let center = pos2(cx, cy);
        let r_face = fw * 0.31;
        let halo_v = self.halo.value.clamp(10.0, 220.0);
        let active_col = if muted { pal.muted_c } else { pal.pri };

        // 3. Halo glow: 10 concentric stroked circles (`ui.py` lines 459-465)
        for i in 0..10 {
            let r = r_face * (1.8 - i as f32 * 0.08);
            let frc = 1.0 - i as f32 / 10.0;
            let a = (halo_v * 0.14 * frc).clamp(0.0, 255.0) as u8;
            p.circle_stroke(center, r, Stroke::new(1.5_f32, with_alpha(active_col, a)));
        }

        // 4. Expanding pulse rings (`ui.py` lines 468-472)
        for &pr in &self.pulses {
            let r = pr * fw * 0.74;
            let a = ((1.0 - pr) * 230.0).clamp(0.0, 255.0) as u8;
            p.circle_stroke(center, r, Stroke::new(1.5_f32, with_alpha(active_col, a)));
        }

        // 5. Spinning arc rings (`ui.py` line 476: 3 concentric segmented rings)
        let ring_specs = [
            (0.48f32, 3.0f32, 115.0f32, 78.0f32),
            (0.40f32, 2.0f32, 78.0f32, 55.0f32),
            (0.32f32, 1.0f32, 56.0f32, 40.0f32),
        ];
        for (idx, &(r_frac, w_r, arc_deg, gap_deg)) in ring_specs.iter().enumerate() {
            let ring_r = fw * r_frac;
            let base_rad = self.rings[idx];
            let a_val = (halo_v * (1.0 - idx as f32 * 0.18)).clamp(35.0, 255.0) as u8;
            let col = with_alpha(active_col, a_val);
            let arc_rad = arc_deg.to_radians();
            let step_rad = (arc_deg + gap_deg).to_radians();
            let mut offset = 0.0f32;
            while offset < TAU {
                draw_arc(&p, center, ring_r, base_rad + offset, arc_rad, w_r, col);
                offset += step_rad;
            }
        }

        // 6. Scanners (`ui.py` lines 489-498)
        let sr = fw * 0.50;
        let sa = (halo_v * 1.5).clamp(40.0, 255.0) as u8;
        let ex_rad = if speaking { 75.0f32 } else { 44.0f32 }.to_radians();
        draw_arc(
            &p,
            center,
            sr,
            self.scan1,
            ex_rad,
            2.5,
            with_alpha(active_col, sa),
        );
        draw_arc(
            &p,
            center,
            sr,
            self.scan2,
            ex_rad,
            1.5,
            with_alpha(pal.acc, sa / 2),
        );

        // 7. 36 radial tick marks (`ui.py` lines 501-509)
        let t_out = fw * 0.497;
        let t_in = fw * 0.474;
        let tick_col = with_alpha(pal.pri, 140);
        for deg in (0..360).step_by(10) {
            let rad = (deg as f32).to_radians();
            let inn = if deg % 30 == 0 { t_in } else { t_in + 6.0 };
            p.line_segment(
                [
                    pos2(cx + t_out * rad.cos(), cy - t_out * rad.sin()),
                    pos2(cx + inn * rad.cos(), cy - inn * rad.sin()),
                ],
                Stroke::new(1.0_f32, tick_col),
            );
        }

        // 8. Crosshair lines (`ui.py` lines 511-517)
        let ch_r = fw * 0.51;
        let gap_h = fw * 0.16;
        let ch_col = with_alpha(pal.pri, (halo_v * 0.5).clamp(20.0, 180.0) as u8);
        p.line_segment([pos2(cx - ch_r, cy), pos2(cx - gap_h, cy)], Stroke::new(1.0_f32, ch_col));
        p.line_segment([pos2(cx + gap_h, cy), pos2(cx + ch_r, cy)], Stroke::new(1.0_f32, ch_col));
        p.line_segment([pos2(cx, cy - ch_r), pos2(cx, cy - gap_h)], Stroke::new(1.0_f32, ch_col));
        p.line_segment([pos2(cx, cy + gap_h), pos2(cx, cy + ch_r)], Stroke::new(1.0_f32, ch_col));

        // 9. Corner brackets (`ui.py` lines 519-527)
        let bl = 24.0;
        let bc = with_alpha(pal.pri, 210);
        let hl = cx - fw * 0.5;
        let hr = cx + fw * 0.5;
        let ht = cy - fw * 0.5;
        let hb = cy + fw * 0.5;
        for (bx, by, dx, dy) in [
            (hl, ht, 1.0f32, 1.0f32),
            (hr, ht, -1.0, 1.0),
            (hl, hb, 1.0, -1.0),
            (hr, hb, -1.0, -1.0),
        ] {
            p.line_segment([pos2(bx, by), pos2(bx + dx * bl, by)], Stroke::new(2.0_f32, bc));
            p.line_segment([pos2(bx, by), pos2(bx, by + dy * bl)], Stroke::new(2.0_f32, bc));
            // Christmas snowflake ornament outside each classic corner bracket!
            if christmas_mode {
                let sf_tint = if lock_in_mode {
                    Color32::from_rgb(255, 220, 225)
                } else {
                    Color32::from_rgb(225, 248, 255)
                };
                draw_snowflake(
                    &p,
                    pos2(bx - dx * 12.0, by - dy * 10.0),
                    (fw * 0.028).clamp(7.0, 12.0),
                    self.time * 0.45 * dx,
                    195,
                    sf_tint,
                    if dx > 0.0 { 0 } else { 2 },
                    3,
                );
            }
        }

        // 10. Classic 8-layer glowing core orb (`ui.py` lines 539-551)
        let orb_r = (fw * 0.27 * self.scale.value).max(20.0);
        let core_base = if muted {
            Color32::from_rgb(200, 0, 50)
        } else if lock_in_mode {
            Color32::from_rgb(135, 8, 16)
        } else {
            // Preserve the iconic deep glowing tone `(r*0.24, g*0.28, b*0.43)` matched to active accent color
            Color32::from_rgb(
                (pal.pri.r() as f32 * 0.26).clamp(0.0, 255.0) as u8,
                (pal.pri.g() as f32 * 0.29).clamp(0.0, 255.0) as u8,
                (pal.pri.b() as f32 * 0.44).clamp(24.0, 255.0) as u8,
            )
        };
        for i in (1..=8).rev() {
            let r2 = orb_r * (i as f32 / 8.0);
            let frc = i as f32 / 8.0;
            let a = (halo_v * 1.1 * frc).clamp(16.0, 235.0) as u8;
            let col = Color32::from_rgba_unmultiplied(
                (core_base.r() as f32 * frc).round() as u8,
                (core_base.g() as f32 * frc).round() as u8,
                (core_base.b() as f32 * frc).round() as u8,
                a,
            );
            p.circle_filled(center, r2, col);
        }
        let name_col = if lock_in_mode {
            Color32::from_rgba_unmultiplied(
                255,
                225,
                228,
                (halo_v * 2.2).clamp(160.0, 255.0) as u8,
            )
        } else {
            with_alpha(pal.pri, (halo_v * 2.0).clamp(90.0, 255.0) as u8)
        };
        p.text(
            center,
            Align2::CENTER_CENTER,
            assistant_name.to_uppercase(),
            FontId::monospace(14.0),
            name_col,
        );

        // 11. Speaking particles (`ui.py` lines 554-558)
        for sd in &self.stardust {
            let a = (sd.life.clamp(0.0, 1.0) * 255.0) as u8;
            p.circle_filled(
                pos2(rect.left() + sd.x, rect.top() + sd.y),
                sd.radius,
                with_alpha(pal.pri, a),
            );
        }

        // 12. Status label (`ui.py` lines 560-581)
        let blink = ((self.time * 2.4) as i32) % 2 == 0;
        let sy = (cy + fw * 0.405).min(rect.bottom() - 56.0);
        let (st_txt, st_col) = if muted {
            ("×  MUTED".to_string(), pal.muted_c)
        } else if speaking {
            ("●  SPEAKING".to_string(), pal.acc)
        } else if lock_in_mode {
            (
                format!("{}  LOCK IN MODE", if blink { "●" } else { "○" }),
                pal.pri,
            )
        } else if hud_state == "THINKING" {
            (
                format!("{}  THINKING", if blink { "◈" } else { "◇" }),
                pal.acc2,
            )
        } else if hud_state == "PROCESSING" {
            (
                format!("{}  PROCESSING", if blink { "▷" } else { "▶" }),
                pal.acc2,
            )
        } else if hud_state == "LISTENING" {
            (
                format!("{}  LISTENING", if blink { "●" } else { "○" }),
                pal.green,
            )
        } else {
            (format!("{}  {hud_state}", if blink { "●" } else { "○" }), pal.pri)
        };
        p.text(
            pos2(cx, sy + 10.0),
            Align2::CENTER_CENTER,
            st_txt,
            FontId::monospace(11.5),
            st_col,
        );

        // 13. Classic 36-bar rectangular waveform (`ui.py` lines 584-596)
        let wy = sy + 24.0;
        let n_bars = WAVEFORM_BARS;
        let bw = ((w - 40.0) / n_bars as f32).clamp(4.0, 8.0);
        let wx0 = cx - (n_bars as f32 * bw) * 0.5;
        for (i, bar) in self.waveform.iter().enumerate() {
            let hgt = bar.value.clamp(2.0, 20.0);
            let cl = if muted {
                pal.muted_c
            } else if speaking {
                if hgt > 12.0 {
                    pal.pri
                } else {
                    pal.pri_dim
                }
            } else if lock_in_mode {
                lerp_color(pal.pri_dim, pal.pri, (hgt / 10.0).clamp(0.0, 1.0))
            } else {
                pal.border_b
            };
            let rx = wx0 + i as f32 * bw;
            let ry = wy + (20.0 - hgt);
            p.rect_filled(
                Rect::from_min_size(pos2(rx, ry), vec2((bw - 1.5).max(2.0), hgt)),
                Rounding::ZERO,
                cl,
            );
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
