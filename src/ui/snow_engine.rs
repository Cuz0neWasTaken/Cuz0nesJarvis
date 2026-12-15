//! Uncapped-FPS 3-layer parallax snow & rotating crystalline snowflake physics engine
//! plus twinkling top `ChristmasGarlandBar` painter.

use std::f32::consts::TAU;

use egui::{pos2, vec2, Color32, Painter, Rect, Stroke};
use rand::Rng;

use crate::ui::christmas_assets::{draw_fairy_bulb, draw_holly_cluster, draw_snowflake};

#[derive(Debug, Clone)]
pub struct SnowParticle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    pub layer: u8, // 0 = far dots, 1 = mid flakes, 2 = near crystalline snowflakes
    pub alpha: f32,
    pub rotation: f32,
    pub rot_speed: f32,
    pub sway_amp: f32,
    pub sway_freq: f32,
    pub sway_phase: f32,
    pub twinkle_phase: f32,
    pub variant: u8,
}

pub struct SnowSimulation {
    particles: Vec<SnowParticle>,
    time: f32,
    width: f32,
    height: f32,
    pub intensity: f32,
}

impl SnowSimulation {
    pub fn new(count: usize, width: f32, height: f32) -> Self {
        let mut sim = Self {
            particles: Vec::with_capacity(count),
            time: 0.0,
            width: width.max(100.0),
            height: height.max(100.0),
            intensity: 1.0,
        };
        sim.populate(count);
        sim
    }

    fn spawn_particle(rng: &mut impl Rng, w: f32, h: f32, random_y: bool) -> SnowParticle {
        let roll: f32 = rng.gen();
        let (layer, radius, vy, alpha, sway_amp) = if roll < 0.45 {
            (
                0,
                rng.gen_range(1.1..2.3),
                rng.gen_range(16.0..32.0),
                rng.gen_range(85.0..155.0),
                rng.gen_range(6.0..14.0),
            )
        } else if roll < 0.80 {
            (
                1,
                rng.gen_range(2.6..5.2),
                rng.gen_range(30.0..54.0),
                rng.gen_range(135.0..205.0),
                rng.gen_range(14.0..28.0),
            )
        } else {
            (
                2,
                rng.gen_range(6.2..11.5),
                rng.gen_range(44.0..76.0),
                rng.gen_range(165.0..235.0),
                rng.gen_range(20.0..38.0),
            )
        };
        SnowParticle {
            x: rng.gen_range(0.0..w.max(1.0)),
            y: if random_y {
                rng.gen_range(0.0..h.max(1.0))
            } else {
                rng.gen_range(-24.0..-4.0)
            },
            vx: rng.gen_range(-8.0..8.0),
            vy,
            radius,
            layer,
            alpha,
            rotation: rng.gen_range(0.0..TAU),
            rot_speed: rng.gen_range(-1.1..1.1),
            sway_amp,
            sway_freq: rng.gen_range(0.6..1.8),
            sway_phase: rng.gen_range(0.0..TAU),
            twinkle_phase: rng.gen_range(0.0..TAU),
            variant: rng.gen_range(0..6),
        }
    }

    fn populate(&mut self, count: usize) {
        let mut rng = rand::thread_rng();
        self.particles.clear();
        for _ in 0..count {
            self.particles
                .push(Self::spawn_particle(&mut rng, self.width, self.height, true));
        }
    }

    pub fn trigger_vortex(&mut self, cx: f32, cy: f32, strength: f32) {
        if !cx.is_finite() || !cy.is_finite() || !strength.is_finite() {
            return;
        }
        for pt in &mut self.particles {
            let dx = pt.x - cx;
            let dy = pt.y - cy;
            let dist = (dx * dx + dy * dy).sqrt().max(24.0);
            if dist < 380.0 {
                let factor = (1.0 - dist / 380.0) * 145.0 * strength;
                // Tangential swirl + gentle outward lift
                pt.vx += (-dy / dist) * factor + (dx / dist) * factor * 0.25;
                pt.vy += (dx / dist) * factor * 0.35 - factor * 0.22;
                pt.rot_speed += (factor * 0.015).clamp(-2.5, 2.5);
            }
        }
    }

    pub fn step(&mut self, dt: f32, width: f32, height: f32, speaking: bool) {
        if !dt.is_finite() || dt <= 0.0 || width < 10.0 || height < 10.0 {
            return;
        }
        let dt = dt.min(0.05);
        // Scale particle positions smoothly if window resized
        if (width - self.width).abs() > 1.0 && self.width > 10.0 {
            let sx = width / self.width;
            for pt in &mut self.particles {
                pt.x *= sx;
            }
        }
        self.width = width;
        self.height = height;
        self.time += dt;

        let wind = (self.time * 0.42).sin() * 22.0 + (self.time * 1.13).cos() * 9.0;
        let boost = if speaking { 1.38 } else { 1.0 };
        let mut rng = rand::thread_rng();

        for pt in &mut self.particles {
            let sway = (self.time * pt.sway_freq + pt.sway_phase).sin() * pt.sway_amp;
            let depth_mul = match pt.layer {
                0 => 0.55,
                1 => 0.85,
                _ => 1.15,
            };
            pt.vx *= (-1.8 * dt).exp();
            pt.x += (wind * depth_mul + sway + pt.vx) * dt;
            pt.y += (pt.vy * boost).max(10.0) * dt;
            pt.rotation = (pt.rotation + pt.rot_speed * dt).rem_euclid(TAU);
            pt.rot_speed *= (-0.3 * dt).exp();
            if pt.rot_speed.abs() < 0.2 {
                pt.rot_speed = if pt.rot_speed >= 0.0 { 0.25 } else { -0.25 };
            }
            pt.twinkle_phase += dt * 2.4;

            if pt.x < -20.0 {
                pt.x = width + 18.0;
            } else if pt.x > width + 20.0 {
                pt.x = -18.0;
            }
            if pt.y > height + 22.0 {
                *pt = Self::spawn_particle(&mut rng, width, height, false);
            }
        }
    }

    pub fn render(&self, p: &Painter, rect: Rect, include_drift: bool, opacity: f32) {
        let op = opacity.clamp(0.0, 1.0) * self.intensity.clamp(0.0, 1.5);
        if op < 0.01 {
            return;
        }
        let tint = Color32::from_rgb(232, 248, 255);
        let origin = rect.min;

        for pt in &self.particles {
            let twinkle = 0.78 + 0.22 * pt.twinkle_phase.sin();
            let a = (pt.alpha * twinkle * op).clamp(0.0, 255.0) as u8;
            if a < 4 {
                continue;
            }
            let pos = origin + vec2(pt.x, pt.y);
            match pt.layer {
                0 => {
                    p.circle_filled(
                        pos,
                        pt.radius,
                        Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), a),
                    );
                }
                1 => {
                    draw_snowflake(p, pos, pt.radius, pt.rotation, a, tint, pt.variant, 2);
                }
                _ => {
                    draw_snowflake(p, pos, pt.radius, pt.rotation, a, tint, pt.variant, 3);
                }
            }
        }

        if include_drift && rect.width() > 40.0 {
            let steps = 28usize;
            let mut prev = pos2(rect.left(), rect.bottom() - 4.0);
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let x = rect.left() + rect.width() * t;
                let h = 5.0
                    + (t * TAU * 1.5 + 0.4).sin() * 2.8
                    + (t * TAU * 3.0).cos() * 1.4;
                let cur = pos2(x, rect.bottom() - h);
                p.line_segment(
                    [prev, cur],
                    Stroke::new(5.0_f32,
                        Color32::from_rgba_unmultiplied(215, 240, 255, (55.0 * op) as u8),
                    ),
                );
                p.line_segment(
                    [prev - vec2(0.0, 2.0), cur - vec2(0.0, 2.0)],
                    Stroke::new(1.8_f32,
                        Color32::from_rgba_unmultiplied(245, 252, 255, (145.0 * op) as u8),
                    ),
                );
                prev = cur;
            }
        }
    }
}

/// Paint the twinkling top Christmas fairy-light garland strip across `rect`.
pub fn paint_christmas_garland(p: &Painter, rect: Rect, time_s: f32) {
    p.rect_filled(rect, 0.0, Color32::from_rgb(4, 12, 9));
    let w = rect.width();
    if w < 30.0 {
        return;
    }

    let bulb_colors = [
        Color32::from_rgb(255, 209, 102), // warm gold
        Color32::from_rgb(255, 77, 94),   // ruby crimson
        Color32::from_rgb(46, 230, 138),  // emerald
        Color32::from_rgb(125, 211, 252), // frost ice
        Color32::from_rgb(255, 159, 67),  // amber
    ];

    let seg_w = 52.0f32;
    let count = ((w / seg_w).ceil() as usize).max(4);
    let step = w / count as f32;

    // Draped dark-evergreen wire scallops
    for i in 0..count {
        let x0 = rect.left() + i as f32 * step;
        let x1 = x0 + step;
        let mut prev = pos2(x0, rect.top() + 3.0);
        for s in 1..=8 {
            let t = s as f32 / 8.0;
            let x = x0 + step * t;
            let sag = (t * std::f32::consts::PI).sin() * 8.5;
            let cur = pos2(x, rect.top() + 3.0 + sag);
            p.line_segment([prev, cur], Stroke::new(1.6_f32, Color32::from_rgb(18, 72, 44)));
            prev = cur;
        }
        // Subtle holly sprigs on every 3rd peak
        if i > 0 && i % 3 == 0 {
            draw_holly_cluster(p, pos2(x0, rect.top() + 6.0), 0.36, 0.0, 210);
        }
        // Twinkling fairy bulb hanging at the lowest point of the scallop
        let bx = (x0 + x1) * 0.5;
        let by = rect.top() + 12.2;
        let col = bulb_colors[i % bulb_colors.len()];
        let twinkle = 0.65 + 0.50 * (time_s * 2.4 + i as f32 * 1.17).sin();
        draw_fairy_bulb(p, pos2(bx, by), 2.8, col, twinkle);
    }

    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0_f32, Color32::from_rgb(22, 62, 48)),
    );
}
