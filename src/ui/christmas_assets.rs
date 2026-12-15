//! GPU vector painters for Christmas assets via `egui::Painter`:
//! 6-fold crystalline snowflakes (6 variants), glossy holly clusters,
//! fluted metallic gold ornament cap, luminous Bethlehem star,
//! multi-layer glowing fairy light bulbs, and scalloped snow caps.

use std::f32::consts::TAU;

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

use crate::ui::theme::with_alpha;

/// Draw a detailed 6-fold symmetric crystalline snowflake with dendritic side branches.
pub fn draw_snowflake(
    p: &Painter,
    center: Pos2,
    radius: f32,
    rot_rad: f32,
    alpha: u8,
    tint: Color32,
    variant: u8,
    detail: u8,
) {
    if radius < 1.2 || alpha < 4 {
        return;
    }
    let col = with_alpha(tint, alpha);
    let soft = with_alpha(tint, (alpha as f32 * 0.35) as u8);
    let lw = (radius * 0.11).clamp(0.75, 2.2);

    // Subtle frosty halo
    if detail >= 2 && radius >= 4.0 {
        p.circle_filled(center, radius * 0.42, with_alpha(tint, (alpha as f32 * 0.14) as u8));
    }

    for arm in 0..6 {
        let ang = rot_rad + (arm as f32) * (TAU / 6.0);
        let dir = vec2(ang.cos(), ang.sin());
        let tip = center + dir * radius;
        p.line_segment([center, tip], Stroke::new(lw, col));

        if detail >= 2 {
            let (b1_frac, b2_frac, branch_ang) = match variant % 6 {
                0 => (0.45, 0.74, 0.62), // Classic dendrite
                1 => (0.38, 0.68, 0.78), // Stellar plate
                2 => (0.34, 0.64, 0.52), // Fernlike star
                3 => (0.50, 0.80, 0.68), // Lacy frost
                4 => (0.42, 0.72, 0.88), // Jeweled hex
                _ => (0.55, 0.82, 0.45), // Delicate needle
            };
            let bl1 = radius * 0.36;
            let base1 = center + dir * (radius * b1_frac);
            for sign in [-1.0f32, 1.0] {
                let ba = ang + sign * branch_ang;
                let end = base1 + vec2(ba.cos(), ba.sin()) * bl1;
                p.line_segment([base1, end], Stroke::new((lw * 0.8).max(0.6), col));
            }
            if detail >= 3 && radius >= 7.0 {
                let bl2 = radius * 0.24;
                let base2 = center + dir * (radius * b2_frac);
                for sign in [-1.0f32, 1.0] {
                    let ba = ang + sign * (branch_ang * 0.9);
                    let end = base2 + vec2(ba.cos(), ba.sin()) * bl2;
                    p.line_segment([base2, end], Stroke::new((lw * 0.65).max(0.5), soft));
                }
            }
        }
    }

    // Center hexagonal crystal core
    if detail >= 2 && radius >= 5.0 {
        let hr = radius * 0.24;
        let mut pts = Vec::with_capacity(6);
        for i in 0..6 {
            let a = rot_rad + (i as f32) * (TAU / 6.0);
            pts.push(center + vec2(a.cos(), a.sin()) * hr);
        }
        p.add(Shape::convex_polygon(
            pts,
            with_alpha(Color32::WHITE, (alpha as f32 * 0.22) as u8),
            Stroke::new(0.8_f32, col),
        ));
    }
}

/// Draw a glowing Christmas fairy-light bulb with radial multi-layer bloom & filament core.
pub fn draw_fairy_bulb(p: &Painter, pos: Pos2, radius: f32, color: Color32, intensity: f32) {
    let inten = intensity.clamp(0.15, 1.35);
    let r = radius.max(1.5);

    // Outer bloom halos
    p.circle_filled(
        pos,
        r * 3.1,
        with_alpha(color, (26.0 * inten).min(255.0) as u8),
    );
    p.circle_filled(
        pos,
        r * 1.9,
        with_alpha(color, (68.0 * inten).min(255.0) as u8),
    );
    // Socket cap
    p.rect_filled(
        Rect::from_center_size(pos - vec2(0.0, r * 0.95), vec2(r * 1.1, r * 0.7)),
        1.0,
        Color32::from_rgb(20, 42, 30),
    );
    // Main bulb glass
    p.circle_filled(
        pos,
        r,
        with_alpha(color, (215.0 * inten).min(255.0) as u8),
    );
    // Hot white filament core
    p.circle_filled(
        pos - vec2(r * 0.22, r * 0.22),
        r * 0.44,
        with_alpha(Color32::WHITE, (220.0 * inten).min(255.0) as u8),
    );
}

/// Draw glossy evergreen holly leaves with 3 shiny ruby berries.
pub fn draw_holly_cluster(p: &Painter, center: Pos2, scale: f32, rot_rad: f32, alpha: u8) {
    let sc = scale.max(0.2);
    let leaf_fill = Color32::from_rgba_unmultiplied(18, 118, 58, alpha);
    let leaf_hi = Color32::from_rgba_unmultiplied(46, 178, 92, alpha);
    let leaf_edge = Color32::from_rgba_unmultiplied(10, 68, 34, alpha);

    for side in [-1.0f32, 1.0] {
        let base_ang = rot_rad + side * 0.72;
        let rot = |lx: f32, ly: f32| -> Pos2 {
            let ca = base_ang.cos();
            let sa = base_ang.sin();
            pos2(
                center.x + (lx * ca - ly * sa) * sc,
                center.y + (lx * sa + ly * ca) * sc,
            )
        };
        let pts = vec![
            rot(0.0, 0.0),
            rot(6.0, -5.5),
            rot(13.0, -4.0),
            rot(19.0, 0.0),
            rot(13.0, 4.0),
            rot(6.0, 5.5),
        ];
        p.add(Shape::convex_polygon(
            pts,
            leaf_fill,
            Stroke::new(1.0 * sc, leaf_edge),
        ));
        p.line_segment([rot(1.5, 0.0), rot(16.0, 0.0)], Stroke::new(0.9 * sc, leaf_hi));
    }

    // 3 glossy crimson berries
    let berry_col = Color32::from_rgba_unmultiplied(228, 34, 54, alpha);
    let berry_hi = Color32::from_rgba_unmultiplied(255, 220, 225, alpha);
    let offsets = [vec2(-3.2, 1.2), vec2(3.2, 1.2), vec2(0.0, -2.6)];
    for off in offsets {
        let bp = center + off * sc;
        let br = 3.1 * sc;
        p.circle_filled(bp, br, berry_col);
        p.circle_filled(bp - vec2(br * 0.3, br * 0.3), br * 0.34, berry_hi);
    }
}

/// Draw metallic fluted gold Christmas bauble ornament cap + hanging loop.
pub fn draw_ornament_cap(p: &Painter, cx: f32, top_y: f32, width: f32, height: f32) {
    let loop_r = (width * 0.24).clamp(4.0, 14.0);
    let loop_center = pos2(cx, top_y - loop_r * 0.85);
    p.circle_stroke(
        loop_center,
        loop_r,
        Stroke::new((width * 0.08).clamp(1.6, 3.2), Color32::from_rgb(255, 214, 102)),
    );
    p.circle_stroke(
        loop_center,
        loop_r * 0.88,
        Stroke::new(1.0_f32, Color32::from_rgb(255, 245, 200)),
    );

    // Fluted gold crown body
    let rect = Rect::from_min_size(pos2(cx - width * 0.5, top_y), vec2(width, height));
    p.rect_filled(rect, 3.5, Color32::from_rgb(218, 165, 48));
    let hi_rect = Rect::from_min_size(
        pos2(cx - width * 0.32, top_y + 1.0),
        vec2(width * 0.26, height - 2.0),
    );
    p.rect_filled(
        hi_rect,
        2.0,
        Color32::from_rgba_unmultiplied(255, 242, 178, 175),
    );
    // Vertical fluting ribs
    for i in 1..6 {
        let rx = rect.left() + width * (i as f32 / 6.0);
        p.line_segment(
            [pos2(rx, rect.top() + 1.5), pos2(rx, rect.bottom() - 1.5)],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(128, 86, 16, 160)),
        );
    }
    p.rect_stroke(
        rect,
        3.5,
        Stroke::new(1.2_f32, Color32::from_rgb(255, 224, 130)),
    );
}

/// Draw a luminous faceted 4-point primary + 4-point secondary Bethlehem Christmas star.
pub fn draw_christmas_star(p: &Painter, center: Pos2, outer_r: f32, rot_rad: f32, glow: f32) {
    let g = glow.clamp(0.4, 1.5);
    // Soft golden radial glow
    p.circle_filled(
        center,
        outer_r * 1.85,
        Color32::from_rgba_unmultiplied(255, 214, 102, (28.0 * g).min(255.0) as u8),
    );
    p.circle_filled(
        center,
        outer_r * 1.15,
        Color32::from_rgba_unmultiplied(255, 228, 135, (62.0 * g).min(255.0) as u8),
    );

    // 8-point star polygon (alternating long & short tips)
    let inner_r = outer_r * 0.28;
    let mid_r = outer_r * 0.54;
    let mut pts = Vec::with_capacity(16);
    for i in 0..16 {
        let ang = rot_rad + (i as f32) * (TAU / 16.0) - std::f32::consts::FRAC_PI_2;
        let r = match i % 4 {
            0 => outer_r,
            2 => mid_r,
            _ => inner_r,
        };
        pts.push(center + vec2(ang.cos(), ang.sin()) * r);
    }
    // Draw triangles from center to keep convex-safe rendering
    for i in 0..pts.len() {
        let next = pts[(i + 1) % pts.len()];
        let col = if i % 2 == 0 {
            Color32::from_rgb(255, 232, 148)
        } else {
            Color32::from_rgb(230, 178, 62)
        };
        p.add(Shape::convex_polygon(
            vec![center, pts[i], next],
            col,
            Stroke::NONE,
        ));
    }
    p.circle_filled(
        center,
        outer_r * 0.24,
        Color32::from_rgba_unmultiplied(255, 255, 240, 235),
    );
}

/// Draw an organic scalloped snowdrift resting along the top edge of `rect`.
pub fn draw_snow_cap(p: &Painter, rect: Rect, depth: f32, alpha: u8) {
    let w = rect.width();
    if w < 12.0 {
        return;
    }
    let steps = ((w / 14.0) as usize).clamp(6, 40);
    let mut prev = pos2(rect.left() + 4.0, rect.top() + 1.0);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let x = rect.left() + 4.0 + (w - 8.0) * t;
        let wave = (t * std::f32::consts::PI * 3.0).sin().abs() * depth * 0.65
            + (t * std::f32::consts::PI).sin() * depth * 0.45;
        let cur = pos2(x, rect.top() + 1.5 + wave);
        p.line_segment(
            [prev, cur],
            Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(228, 246, 255, alpha)),
        );
        p.line_segment(
            [prev + vec2(0.0, 1.5), cur + vec2(0.0, 1.5)],
            Stroke::new(1.2_f32,
                Color32::from_rgba_unmultiplied(150, 210, 240, (alpha as f32 * 0.5) as u8),
            ),
        );
        prev = cur;
    }
}
