//! Animated fade+slide overlays:
//! - `SetupOverlay` (Gemini API key setup)
//! - `CustomizeOverlay` (Assistant Name, Your Name, 4 Holiday Theme presets, interactive HSV HueWheel, hex input)
//! - `RemoteKeyOverlay` (real QR matrix via `qrcode` crate, 6-char PIN, 10-min countdown, refresh)
//! - `ClipboardPanel` (slides smoothly in from right with quick actions)
//! - `CameraPreview` (floating live vision frame preview)

use std::f32::consts::TAU;
use std::time::Instant;

use egui::{pos2, vec2, Color32, Context, FontId, Rect, Rounding, Sense, Stroke, TextureHandle};
use qrcode::QrCode;

use crate::memory::config_manager;
use crate::telegram::TelegramStatus;
use crate::ui::animations::SlideAnim;
use crate::ui::theme::{
    classic_jarvis_palette, color_to_hex, hex_rgb, hsv_to_rgb, rgb_to_hsv, with_alpha, Palette,
    DEFAULT_UI_COLOR,
};

pub struct CustomizeState {
    pub anim: SlideAnim,
    pub asst_name: String,
    pub user_name: String,
    pub christmas_enabled: bool,
    pub custom_hex: String,
    pub orig_christmas: bool,
    pub orig_hex: String,
    pub hue: f32,
}

impl CustomizeState {
    pub fn new(christmas_enabled: bool, pal: &Palette) -> Self {
        let (h, _, _) = rgb_to_hsv(pal.pri);
        let hex = color_to_hex(pal.pri);
        Self {
            anim: SlideAnim::new(0.24),
            asst_name: config_manager::get_assistant_name(),
            user_name: config_manager::get_user_name(),
            christmas_enabled,
            custom_hex: hex.clone(),
            orig_christmas: christmas_enabled,
            orig_hex: hex,
            hue: h,
        }
    }

    pub fn open(&mut self, christmas_enabled: bool, current_hex: &str) {
        self.asst_name = config_manager::get_assistant_name();
        self.user_name = config_manager::get_user_name();
        self.christmas_enabled = christmas_enabled;
        self.orig_christmas = christmas_enabled;
        let hex = if hex_rgb(current_hex).is_some() {
            current_hex.to_lowercase()
        } else {
            DEFAULT_UI_COLOR.to_string()
        };
        self.custom_hex = hex.clone();
        self.orig_hex = hex;
        if let Some(c) = hex_rgb(&self.custom_hex) {
            self.hue = rgb_to_hsv(c).0;
        }
        self.anim.set_open(true);
    }
}

pub enum CustomizeAction {
    None,
    Preview {
        palette: Palette,
        hex: String,
        christmas: bool,
    },
    Apply {
        asst_name: String,
        user_name: String,
        palette: Palette,
        hex: String,
        christmas: bool,
    },
    Cancel {
        palette: Palette,
        hex: String,
        christmas: bool,
    },
}

fn build_accent_palette(hex: &str) -> Palette {
    let base = classic_jarvis_palette();
    if let Some(c) = hex_rgb(hex) {
        if hex.eq_ignore_ascii_case(DEFAULT_UI_COLOR) {
            base
        } else {
            base.with_custom_accent(c)
        }
    } else {
        base
    }
}

pub fn show_customize_overlay(
    ctx: &Context,
    st: &mut CustomizeState,
    pal: &Palette,
) -> CustomizeAction {
    if !st.anim.is_visible() {
        return CustomizeAction::None;
    }
    let e = st.anim.eased();
    let mut action = CustomizeAction::None;

    let screen = ctx.screen_rect();
    let backdrop = egui::Area::new(egui::Id::new("customize_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min);
    backdrop.show(ctx, |ui| {
        let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(
            screen,
            0.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, (175.0 * e) as u8),
        );
        if resp.clicked() {
            st.anim.set_open(false);
            action = CustomizeAction::Cancel {
                palette: build_accent_palette(&st.orig_hex),
                hex: st.orig_hex.clone(),
                christmas: st.orig_christmas,
            };
        }
    });

    let card_w = 430.0;
    let card_h = 540.0;
    let slide_y = (1.0 - e) * 24.0;
    let pos = pos2(
        screen.center().x - card_w * 0.5,
        screen.center().y - card_h * 0.5 + slide_y,
    );

    egui::Area::new(egui::Id::new("customize_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let alpha = (255.0 * e) as u8;
            let frame = egui::Frame::none()
                .fill(with_alpha(pal.dark, alpha))
                .stroke(Stroke::new(1.5_f32, with_alpha(pal.border_b, alpha)))
                .rounding(Rounding::same(8.0))
                .inner_margin(egui::Margin::same(22.0));

            frame.show(ui, |ui| {
                ui.set_width(card_w - 44.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("⚙   CUSTOMISE ASSISTANT")
                            .monospace()
                            .strong()
                            .size(14.5)
                            .color(with_alpha(pal.pri, alpha)),
                    );
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);

                ui.label(
                    egui::RichText::new("ASSISTANT NAME")
                        .monospace()
                        .size(10.0)
                        .color(with_alpha(pal.text_dim, alpha)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut st.asst_name)
                        .desired_width(f32::INFINITY)
                        .font(FontId::monospace(13.0)),
                );
                ui.add_space(8.0);

                ui.label(
                    egui::RichText::new("YOUR NAME  (leave blank for default sir / efendim)")
                        .monospace()
                        .size(10.0)
                        .color(with_alpha(pal.text_dim, alpha)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut st.user_name)
                        .desired_width(f32::INFINITY)
                        .font(FontId::monospace(13.0)),
                );
                ui.add_space(10.0);

                // Theme Mode: Classic JARVIS vs Rebuilt Christmas Theme
                ui.label(
                    egui::RichText::new("THEME MODE")
                        .monospace()
                        .size(10.0)
                        .color(with_alpha(pal.text_dim, alpha)),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let half = ((card_w - 44.0) - 8.0) * 0.5;
                    for (lbl, is_xmas) in [
                        ("◈  CLASSIC JARVIS", false),
                        ("❄  CHRISTMAS THEME", true),
                    ] {
                        let active = st.christmas_enabled == is_xmas;
                        let btn = egui::Button::new(
                            egui::RichText::new(lbl)
                                .monospace()
                                .strong()
                                .size(10.5)
                                .color(if active { pal.pri } else { pal.text_med }),
                        )
                        .fill(if active { pal.pri_gho } else { pal.panel2 })
                        .stroke(Stroke::new(
                            if active { 1.5_f32 } else { 1.0_f32 },
                            if active { pal.pri } else { pal.border },
                        ))
                        .min_size(vec2(half, 32.0));
                        if ui.add(btn).clicked() {
                            st.christmas_enabled = is_xmas;
                            action = CustomizeAction::Preview {
                                palette: build_accent_palette(&st.custom_hex),
                                hex: st.custom_hex.clone(),
                                christmas: st.christmas_enabled,
                            };
                        }
                    }
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("UI COLOUR  —  drag the handle")
                            .monospace()
                            .size(10.0)
                            .color(with_alpha(pal.text_dim, alpha)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let def_btn = egui::Button::new(
                            egui::RichText::new("DEFAULT")
                                .monospace()
                                .strong()
                                .size(9.5)
                                .color(pal.text_med),
                        )
                        .fill(pal.panel2)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .min_size(vec2(66.0, 20.0));
                        if ui.add(def_btn).clicked() {
                            st.custom_hex = DEFAULT_UI_COLOR.to_string();
                            if let Some(c) = hex_rgb(DEFAULT_UI_COLOR) {
                                st.hue = rgb_to_hsv(c).0;
                            }
                            action = CustomizeAction::Preview {
                                palette: build_accent_palette(&st.custom_hex),
                                hex: st.custom_hex.clone(),
                                christmas: st.christmas_enabled,
                            };
                        }
                    });
                });
                ui.add_space(6.0);

                // Interactive HSV HueWheel (`ui.py` lines 1151-1240)
                ui.vertical_centered(|ui| {
                    let wheel_sz = 142.0;
                    let (wrect, wresp) =
                        ui.allocate_exact_size(vec2(wheel_sz, wheel_sz), Sense::click_and_drag());
                    let wp = ui.painter();
                    let wcenter = wrect.center();
                    let outer_r = wheel_sz * 0.48;
                    let inner_r = wheel_sz * 0.31;
                    let ring_r = (outer_r + inner_r) * 0.5;
                    let ring_w = outer_r - inner_r;

                    let segs = 72usize;
                    for i in 0..segs {
                        let a0 = (i as f32 / segs as f32) * TAU;
                        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
                        let col = hsv_to_rgb(i as f32 / segs as f32, 1.0, 1.0);
                        wp.line_segment(
                            [
                                wcenter + vec2(a0.cos(), a0.sin()) * ring_r,
                                wcenter + vec2(a1.cos(), a1.sin()) * ring_r,
                            ],
                            Stroke::new(ring_w, col),
                        );
                    }

                    let picked = hex_rgb(&st.custom_hex)
                        .unwrap_or_else(|| hsv_to_rgb(st.hue, 1.0, 1.0));
                    wp.circle_filled(wcenter, inner_r * 0.78, picked);
                    wp.circle_stroke(wcenter, inner_r * 0.78, Stroke::new(1.0_f32, pal.border_b));

                    let handle_ang = st.hue * TAU;
                    let hpos = wcenter + vec2(handle_ang.cos(), handle_ang.sin()) * ring_r;
                    wp.circle_filled(hpos, 7.5, Color32::WHITE);
                    wp.circle_stroke(hpos, 7.5, Stroke::new(2.0_f32, Color32::from_rgb(0, 6, 10)));

                    if wresp.dragged() || wresp.clicked() {
                        if let Some(mp) = wresp.interact_pointer_pos() {
                            let d = mp - wcenter;
                            let ang = d.y.atan2(d.x).rem_euclid(TAU);
                            st.hue = ang / TAU;
                            let col = hsv_to_rgb(st.hue, 1.0, 1.0);
                            st.custom_hex = color_to_hex(col);
                            action = CustomizeAction::Preview {
                                palette: build_accent_palette(&st.custom_hex),
                                hex: st.custom_hex.clone(),
                                christmas: st.christmas_enabled,
                            };
                        }
                    }
                });

                ui.add_space(6.0);
                let hex_resp = ui.add(
                    egui::TextEdit::singleline(&mut st.custom_hex)
                        .desired_width(f32::INFINITY)
                        .font(FontId::monospace(12.5)),
                );
                if hex_resp.changed() {
                    if let Some(col) = hex_rgb(&st.custom_hex) {
                        st.hue = rgb_to_hsv(col).0;
                        action = CustomizeAction::Preview {
                            palette: build_accent_palette(&st.custom_hex),
                            hex: st.custom_hex.trim().to_lowercase(),
                            christmas: st.christmas_enabled,
                        };
                    }
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let half = ((card_w - 44.0) - 10.0) * 0.5;
                    let apply_btn = egui::Button::new(
                        egui::RichText::new("▸  APPLY CHANGES")
                            .monospace()
                            .strong()
                            .color(pal.pri),
                    )
                    .fill(pal.pri_gho)
                    .stroke(Stroke::new(1.3_f32, pal.pri))
                    .min_size(vec2(half, 34.0));

                    if ui.add(apply_btn).clicked() {
                        st.anim.set_open(false);
                        let norm_hex = if hex_rgb(&st.custom_hex).is_some() {
                            st.custom_hex.trim().to_lowercase()
                        } else {
                            DEFAULT_UI_COLOR.to_string()
                        };
                        action = CustomizeAction::Apply {
                            asst_name: st.asst_name.clone(),
                            user_name: st.user_name.clone(),
                            palette: build_accent_palette(&norm_hex),
                            hex: norm_hex,
                            christmas: st.christmas_enabled,
                        };
                    }

                    let cancel_btn = egui::Button::new(
                        egui::RichText::new("CANCEL")
                            .monospace()
                            .color(pal.text_med),
                    )
                    .fill(pal.panel2)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .min_size(vec2(half, 34.0));

                    if ui.add(cancel_btn).clicked() {
                        st.anim.set_open(false);
                        action = CustomizeAction::Cancel {
                            palette: build_accent_palette(&st.orig_hex),
                            hex: st.orig_hex.clone(),
                            christmas: st.orig_christmas,
                        };
                    }
                });
            });
        });

    action
}

pub struct RemoteOverlayState {
    pub anim: SlideAnim,
    pub url: String,
    pub key: String,
    pub qr_url: String,
    pub manual_url: String,
    pub created_at: Instant,
    pub connected: bool,
}

impl RemoteOverlayState {
    pub fn new() -> Self {
        Self {
            anim: SlideAnim::new(0.24),
            url: String::new(),
            key: String::new(),
            qr_url: String::new(),
            manual_url: String::new(),
            created_at: Instant::now(),
            connected: false,
        }
    }

    pub fn open(&mut self, url: String, key: String, qr_url: String, manual_url: String) {
        self.url = url;
        self.key = key;
        self.qr_url = qr_url;
        self.manual_url = manual_url;
        self.created_at = Instant::now();
        self.connected = false;
        self.anim.set_open(true);
    }
}

/// Returns `true` if user clicked Refresh Key.
pub fn show_remote_overlay(ctx: &Context, st: &mut RemoteOverlayState, pal: &Palette) -> bool {
    if !st.anim.is_visible() {
        return false;
    }
    let e = st.anim.eased();
    let mut refresh = false;
    let screen = ctx.screen_rect();

    egui::Area::new(egui::Id::new("remote_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, r) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (175.0 * e) as u8),
            );
            if r.clicked() {
                st.anim.set_open(false);
            }
        });

    let card_w = 390.0;
    let card_h = 460.0;
    let pos = pos2(
        screen.center().x - card_w * 0.5,
        screen.center().y - card_h * 0.5 + (1.0 - e) * 22.0,
    );

    egui::Area::new(egui::Id::new("remote_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let alpha = (255.0 * e) as u8;
            let frame = egui::Frame::none()
                .fill(with_alpha(pal.dark, alpha))
                .stroke(Stroke::new(1.5_f32, with_alpha(pal.border_b, alpha)))
                .rounding(Rounding::same(10.0))
                .inner_margin(egui::Margin::same(22.0));
            frame.show(ui, |ui| {
                ui.set_width(card_w - 44.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("◉  REMOTE CONTROL")
                            .monospace()
                            .strong()
                            .size(15.0)
                            .color(pal.pri),
                    );
                    ui.add_space(6.0);
                    if st.connected {
                        ui.label(
                            egui::RichText::new("●  PHONE CONNECTED")
                                .monospace()
                                .strong()
                                .size(13.0)
                                .color(pal.green),
                        );
                    } else {
                        let rem = 600i64 - st.created_at.elapsed().as_secs() as i64;
                        let rem = rem.max(0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Scan QR or visit http://{}  ({}:{:02})",
                                st.manual_url,
                                rem / 60,
                                rem % 60
                            ))
                            .monospace()
                            .size(10.5)
                            .color(pal.text_med),
                        );
                    }

                    ui.add_space(12.0);
                    // Render native QR code matrix!
                    let qr_sz = 190.0;
                    let (qrect, _) = ui.allocate_exact_size(vec2(qr_sz, qr_sz), Sense::hover());
                    let qp = ui.painter();
                    qp.rect_filled(qrect, Rounding::same(8.0), Color32::WHITE);
                    if let Ok(code) = QrCode::new(st.qr_url.as_bytes()) {
                        let w_mod = code.width();
                        let pad = 12.0;
                        let cell = (qr_sz - pad * 2.0) / w_mod as f32;
                        for y in 0..w_mod {
                            for x in 0..w_mod {
                                if code[(x, y)] == qrcode::Color::Dark {
                                    let r = Rect::from_min_size(
                                        pos2(
                                            qrect.left() + pad + x as f32 * cell,
                                            qrect.top() + pad + y as f32 * cell,
                                        ),
                                        vec2(cell.ceil(), cell.ceil()),
                                    );
                                    qp.rect_filled(r, 0.0, Color32::from_rgb(10, 14, 18));
                                }
                            }
                        }
                    }

                    ui.add_space(14.0);
                    ui.label(
                        egui::RichText::new("ONE-TIME PIN")
                            .monospace()
                            .size(10.0)
                            .color(pal.text_dim),
                    );
                    ui.label(
                        egui::RichText::new(&st.key)
                            .monospace()
                            .strong()
                            .size(26.0)
                            .color(pal.acc),
                    );
                    ui.add_space(14.0);

                    ui.horizontal(|ui| {
                        let half = ((card_w - 44.0) - 10.0) * 0.5;
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("↻  NEW KEY").monospace().color(pal.pri),
                                )
                                .fill(pal.pri_gho)
                                .stroke(Stroke::new(1.0_f32, pal.pri))
                                .min_size(vec2(half, 32.0)),
                            )
                            .clicked()
                        {
                            refresh = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("CLOSE").monospace().color(pal.text_med),
                                )
                                .fill(pal.panel2)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .min_size(vec2(half, 32.0)),
                            )
                            .clicked()
                        {
                            st.anim.set_open(false);
                        }
                    });
                });
            });
        });

    refresh
}

pub struct SetupOverlayState {
    pub anim: SlideAnim,
    pub key_input: String,
    pub err_msg: String,
}

impl SetupOverlayState {
    pub fn new(initially_open: bool) -> Self {
        let mut anim = SlideAnim::new(0.24);
        anim.set_open(initially_open);
        if initially_open {
            anim.progress = 1.0;
        }
        Self {
            anim,
            key_input: config_manager::get_gemini_key().unwrap_or_default(),
            err_msg: String::new(),
        }
    }
}

/// Returns `Some(key)` when saved.
pub fn show_setup_overlay(ctx: &Context, st: &mut SetupOverlayState, pal: &Palette) -> Option<String> {
    if !st.anim.is_visible() {
        return None;
    }
    let e = st.anim.eased();
    let screen = ctx.screen_rect();
    let mut saved = None;

    egui::Area::new(egui::Id::new("setup_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (195.0 * e) as u8),
            );
        });

    let card_w = 430.0;
    let card_h = 250.0;
    let pos = pos2(
        screen.center().x - card_w * 0.5,
        screen.center().y - card_h * 0.5 + (1.0 - e) * 20.0,
    );

    egui::Area::new(egui::Id::new("setup_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let alpha = (255.0 * e) as u8;
            let frame = egui::Frame::none()
                .fill(with_alpha(pal.dark, alpha))
                .stroke(Stroke::new(1.6_f32, with_alpha(pal.pri, alpha)))
                .rounding(Rounding::same(10.0))
                .inner_margin(egui::Margin::same(24.0));
            frame.show(ui, |ui| {
                ui.set_width(card_w - 48.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("❄  J.A.R.V.I.S  SETUP")
                            .monospace()
                            .strong()
                            .size(16.0)
                            .color(pal.pri),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Enter your Google Gemini API Key to activate JARVIS")
                            .monospace()
                            .size(11.0)
                            .color(pal.text_med),
                    );
                });
                ui.add_space(14.0);
                ui.add(
                    egui::TextEdit::singleline(&mut st.key_input)
                        .password(true)
                        .hint_text("AIza...")
                        .desired_width(f32::INFINITY)
                        .font(FontId::monospace(13.0)),
                );
                if !st.err_msg.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(&st.err_msg)
                            .monospace()
                            .size(10.5)
                            .color(pal.red),
                    );
                }
                ui.add_space(14.0);
                let btn = egui::Button::new(
                    egui::RichText::new("▸  ACTIVATE J.A.R.V.I.S")
                        .monospace()
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(pal.pri)
                .min_size(vec2(card_w - 48.0, 36.0));
                if ui.add(btn).clicked() {
                    let k = st.key_input.trim().to_string();
                    if k.len() < 16 {
                        st.err_msg = "API key looks too short — please check it.".into();
                    } else {
                        st.err_msg.clear();
                        st.anim.set_open(false);
                        saved = Some(k);
                    }
                }
            });
        });

    saved
}

pub struct ClipboardOverlayState {
    pub anim: SlideAnim,
    pub text: String,
    pub shown_at: Instant,
}

impl ClipboardOverlayState {
    pub fn new() -> Self {
        Self {
            anim: SlideAnim::new(0.24),
            text: String::new(),
            shown_at: Instant::now(),
        }
    }

    pub fn trigger(&mut self, text: String) {
        self.text = text;
        self.shown_at = Instant::now();
        self.anim.set_open(true);
    }
}

/// Returns `Some(prompt)` if user clicked one of the quick clipboard actions.
pub fn show_clipboard_panel(
    ctx: &Context,
    st: &mut ClipboardOverlayState,
    pal: &Palette,
) -> Option<String> {
    if st.anim.open && st.shown_at.elapsed().as_secs() >= 9 {
        st.anim.set_open(false);
    }
    if !st.anim.is_visible() {
        return None;
    }
    let e = st.anim.eased();
    let screen = ctx.screen_rect();
    let card_w = 270.0;
    let slide_x = (1.0 - e) * 40.0;
    let pos = pos2(screen.right() - card_w - 18.0 + slide_x, screen.top() + 80.0);
    let mut prompt_out = None;

    egui::Area::new(egui::Id::new("clipboard_panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let alpha = (255.0 * e) as u8;
            let frame = egui::Frame::none()
                .fill(with_alpha(pal.dark, alpha))
                .stroke(Stroke::new(1.3_f32, with_alpha(pal.acc, alpha)))
                .rounding(Rounding::same(8.0))
                .inner_margin(egui::Margin::same(12.0));
            frame.show(ui, |ui| {
                ui.set_width(card_w - 24.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("◈ CLIPBOARD")
                            .monospace()
                            .strong()
                            .size(10.5)
                            .color(pal.acc),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            st.anim.set_open(false);
                        }
                    });
                });
                let preview: String = st.text.chars().take(90).collect();
                ui.label(
                    egui::RichText::new(preview)
                        .monospace()
                        .size(10.0)
                        .color(pal.text_med),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    for (lbl, verb) in [
                        ("Explain", "Explain this clearly:"),
                        ("Summarize", "Summarize this briefly:"),
                        ("Translate", "Translate this to English:"),
                    ] {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(lbl).monospace().size(10.0).color(pal.pri),
                                )
                                .fill(pal.panel2)
                                .stroke(Stroke::new(1.0_f32, pal.border)),
                            )
                            .clicked()
                        {
                            prompt_out = Some(format!("{verb}\n\n{}", st.text));
                            st.anim.set_open(false);
                        }
                    }
                });
            });
        });

    prompt_out
}

pub fn show_camera_preview(
    ctx: &Context,
    anim: &mut SlideAnim,
    tex: &Option<TextureHandle>,
    pal: &Palette,
) -> bool {
    if !anim.is_visible() {
        return false;
    }
    let Some(t) = tex else {
        return false;
    };
    let e = anim.eased();
    let screen = ctx.screen_rect();
    let mut close = false;
    let pos = pos2(screen.left() + 168.0, screen.top() + 80.0 + (1.0 - e) * 16.0);

    egui::Area::new(egui::Id::new("camera_preview"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let alpha = (255.0 * e) as u8;
            let frame = egui::Frame::none()
                .fill(with_alpha(pal.dark, alpha))
                .stroke(Stroke::new(1.4_f32, with_alpha(pal.pri, alpha)))
                .rounding(Rounding::same(8.0))
                .inner_margin(egui::Margin::same(8.0));
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("◉  VISION FEED")
                            .monospace()
                            .strong()
                            .size(10.0)
                            .color(pal.pri),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            close = true;
                        }
                    });
                });
                ui.image((t.id(), vec2(260.0, 150.0)));
            });
        });
    close
}

// ── Telegram Remote Control Overlay ──────────────────────────────────────────

pub struct TelegramOverlayState {
    pub anim: SlideAnim,
    pub token_input: String,
    pub show_token: bool,
    pub status_hint: String,
}

impl TelegramOverlayState {
    pub fn new() -> Self {
        Self {
            anim: SlideAnim::new(0.24),
            token_input: config_manager::get_telegram_token().unwrap_or_default(),
            show_token: false,
            status_hint: String::new(),
        }
    }

    pub fn open(&mut self) {
        self.token_input = config_manager::get_telegram_token().unwrap_or_default();
        self.status_hint.clear();
        self.anim.set_open(true);
    }
}

pub enum TelegramOverlayAction {
    None,
    SaveAndConnect { token: String },
    ToggleEnabled(bool),
    GeneratePairCode,
    RevokeAllChats,
    ClearToken,
}

pub fn show_telegram_overlay(
    ctx: &Context,
    st: &mut TelegramOverlayState,
    tg: &TelegramStatus,
    pal: &Palette,
) -> TelegramOverlayAction {
    if !st.anim.is_visible() {
        return TelegramOverlayAction::None;
    }
    let e = st.anim.eased();
    let mut action = TelegramOverlayAction::None;
    let screen = ctx.screen_rect();

    egui::Area::new(egui::Id::new("telegram_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, r) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (175.0 * e) as u8),
            );
            if r.clicked() {
                st.anim.set_open(false);
            }
        });

    let card_w = 460.0;
    let card_h = 520.0;
    let pos = pos2(
        screen.center().x - card_w * 0.5,
        screen.center().y - card_h * 0.5 + (1.0 - e) * 22.0,
    );

    egui::Area::new(egui::Id::new("telegram_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let alpha = (255.0 * e) as u8;
            let frame = egui::Frame::none()
                .fill(with_alpha(pal.dark, alpha))
                .stroke(Stroke::new(1.5_f32, with_alpha(pal.border_b, alpha)))
                .rounding(Rounding::same(10.0))
                .inner_margin(egui::Margin::same(22.0));
            frame.show(ui, |ui| {
                ui.set_width(card_w - 44.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("◉  TELEGRAM REMOTE CONTROL")
                            .monospace()
                            .strong()
                            .size(15.0)
                            .color(pal.pri),
                    );
                    ui.add_space(4.0);
                    let (status_txt, status_col) = if tg.connected {
                        (
                            format!("●  CONNECTED  (@{})", tg.bot_username),
                            pal.green,
                        )
                    } else if tg.has_token && tg.enabled {
                        ("○  CONNECTING TO TELEGRAM...".into(), pal.acc)
                    } else if tg.has_token {
                        ("○  PAUSED".into(), pal.text_med)
                    } else {
                        ("○  NOT CONFIGURED".into(), pal.text_dim)
                    };
                    ui.label(
                        egui::RichText::new(status_txt)
                            .monospace()
                            .strong()
                            .size(11.5)
                            .color(status_col),
                    );
                });

                if !tg.last_error.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("ERR: {}", tg.last_error))
                            .monospace()
                            .size(10.0)
                            .color(pal.red),
                    );
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);

                // Step 1: Bot Token
                ui.label(
                    egui::RichText::new("1. BOT TOKEN  (from @BotFather -> /newbot)")
                        .monospace()
                        .strong()
                        .size(10.0)
                        .color(pal.text_med),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut st.token_input)
                            .password(!st.show_token)
                            .hint_text("123456789:AAEh...")
                            .desired_width((card_w - 44.0) - 68.0)
                            .font(FontId::monospace(12.0)),
                    );
                    let eye_lbl = if st.show_token { "HIDE" } else { "SHOW" };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(eye_lbl)
                                    .monospace()
                                    .size(9.5)
                                    .color(pal.text_med),
                            )
                            .fill(pal.panel2)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .min_size(vec2(58.0, 26.0)),
                        )
                        .clicked()
                    {
                        st.show_token = !st.show_token;
                    }
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    let w3 = ((card_w - 44.0) - 12.0) / 3.0;
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("▸ SAVE & CONNECT")
                                    .monospace()
                                    .strong()
                                    .size(10.0)
                                    .color(pal.pri),
                            )
                            .fill(pal.pri_gho)
                            .stroke(Stroke::new(1.2_f32, pal.pri))
                            .min_size(vec2(w3 * 1.35, 30.0)),
                        )
                        .clicked()
                    {
                        let tok = st.token_input.trim().to_string();
                        if tok.contains(':') && tok.len() >= 20 {
                            st.status_hint.clear();
                            action = TelegramOverlayAction::SaveAndConnect { token: tok };
                        } else {
                            st.status_hint =
                                "Token format looks invalid (expected digits:secret from @BotFather)."
                                    .into();
                        }
                    }

                    let toggle_lbl = if tg.enabled { "PAUSE BOT" } else { "RESUME BOT" };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(toggle_lbl)
                                    .monospace()
                                    .size(10.0)
                                    .color(pal.acc),
                            )
                            .fill(pal.panel2)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .min_size(vec2(w3 * 0.9, 30.0)),
                        )
                        .clicked()
                    {
                        action = TelegramOverlayAction::ToggleEnabled(!tg.enabled);
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("CLEAR")
                                    .monospace()
                                    .size(10.0)
                                    .color(pal.red),
                            )
                            .fill(pal.panel2)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .min_size(vec2(w3 * 0.72, 30.0)),
                        )
                        .clicked()
                    {
                        st.token_input.clear();
                        action = TelegramOverlayAction::ClearToken;
                    }
                });

                if !st.status_hint.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(&st.status_hint)
                            .monospace()
                            .size(9.5)
                            .color(pal.red),
                    );
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // Step 2: One-Time Pairing Code
                ui.label(
                    egui::RichText::new("2. PAIR YOUR TELEGRAM ACCOUNT  (10-min single-use)")
                        .monospace()
                        .strong()
                        .size(10.0)
                        .color(pal.text_med),
                );
                ui.add_space(6.0);

                egui::Frame::none()
                    .fill(pal.panel2)
                    .stroke(Stroke::new(1.0_f32, pal.border_a))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            if let Some(code) = &tg.pair_code {
                                ui.label(
                                    egui::RichText::new(format!("/pair {code}"))
                                        .monospace()
                                        .strong()
                                        .size(22.0)
                                        .color(pal.acc),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Send this to your bot in Telegram  ({}:{:02} left)",
                                        tg.pair_remaining_secs / 60,
                                        tg.pair_remaining_secs % 60
                                    ))
                                    .monospace()
                                    .size(9.5)
                                    .color(pal.text_dim),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new("Click NEW PAIR CODE to authorize a Telegram account")
                                        .monospace()
                                        .size(10.0)
                                        .color(pal.text_dim),
                                );
                            }
                        });
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let half = ((card_w - 44.0) - 8.0) * 0.5;
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("↻  NEW PAIR CODE")
                                    .monospace()
                                    .size(10.5)
                                    .color(pal.pri),
                            )
                            .fill(pal.pri_gho)
                            .stroke(Stroke::new(1.0_f32, pal.pri))
                            .min_size(vec2(half, 30.0)),
                        )
                        .clicked()
                    {
                        action = TelegramOverlayAction::GeneratePairCode;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("×  REVOKE ALL CHATS")
                                    .monospace()
                                    .size(10.5)
                                    .color(pal.red),
                            )
                            .fill(pal.panel2)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .min_size(vec2(half, 30.0)),
                        )
                        .clicked()
                    {
                        action = TelegramOverlayAction::RevokeAllChats;
                    }
                });

                ui.add_space(10.0);
                let paired_txt = if tg.allowed_chats.is_empty() {
                    "Authorized Chats: None (locked — nobody can control your PC yet)".to_string()
                } else {
                    let list: Vec<String> =
                        tg.allowed_chats.iter().map(|id| id.to_string()).collect();
                    format!("Authorized Chat IDs: {}", list.join(", "))
                };
                ui.label(
                    egui::RichText::new(paired_txt)
                        .monospace()
                        .size(10.0)
                        .color(if tg.allowed_chats.is_empty() {
                            pal.text_dim
                        } else {
                            pal.green
                        }),
                );

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(
                        "35+ Commands: /time · /status · /weather · /news · /screenshot · /camera · /volume · /playpause · /open · /close · /lock · /sleep · /restart · /shutdown · /remind · /help",
                    )
                    .monospace()
                    .size(9.5)
                    .color(pal.text_dim),
                );

                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("CLOSE")
                                .monospace()
                                .color(pal.text_med),
                        )
                        .fill(pal.panel2)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .min_size(vec2(card_w - 44.0, 32.0)),
                    )
                    .clicked()
                {
                    st.anim.set_open(false);
                }
            });
        });

    action
}
