//! Uncapped-FPS GPU `eframe::App` MainWindow for J.A.R.V.I.S.
//!
//! Renders at uncapped framerate (`vsync: false` + continuous `request_repaint()`)
//! with smooth delta-time physics across:
//! - Top twinkling `ChristmasGarlandBar`
//! - Header (`MARK XLIX`, animated gear toggle, title, live clock)
//! - Left Panel (5 smooth gradient `MetricBar`s + uptime/procs/OS + 3 glowing badges)
//! - Center Split (Christmas Snow-Globe Orb + sliding `ContentPanel` briefing)
//! - Right Panel (Activity Log + animated snow-capped `FileDropZone` + Command Input + Interrupt + Mute)
//! - Sliding Controls Quick Drawer (`REMOTE CONTROL`, `FULLSCREEN [F11]`, `DESKTOP SHORTCUT`, `AUTO-START`, `CUSTOMISE`, `MORNING BRIEF`, `SNOWFALL`)
//! - Animated Overlays (`Setup`, `Customize`, `RemoteKey`, `Clipboard`, `CameraPreview`)
//! - Full-window non-blocking multi-layer snowfall overlay + live uncapped FPS counter!

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use chrono::Local;
use eframe::egui;
use egui::{
    pos2, vec2, Align2, Color32, Context, FontId, Key, LayerId, Order, Rect, Rounding, Sense,
    Stroke, TextureHandle, TextureOptions,
};

use crate::core::paths::{configure_hidden, desktop_dir};
use crate::dashboard::server::DashboardHandle;
use crate::memory::config_manager;
use crate::telegram::TelegramHandle;
use crate::ui::animations::{FpsTracker, SlideAnim, SmoothValue};
use crate::ui::christmas_assets::{draw_snow_cap, draw_snowflake};
use crate::ui::christmas_orb::ChristmasOrbState;
use crate::ui::overlays::{
    show_camera_preview, show_clipboard_panel, show_customize_overlay, show_remote_overlay,
    show_setup_overlay, show_telegram_overlay, ClipboardOverlayState, CustomizeAction,
    CustomizeState, RemoteOverlayState, SetupOverlayState, TelegramOverlayAction,
    TelegramOverlayState,
};
use crate::ui::snow_engine::{paint_christmas_garland, SnowSimulation};
use crate::ui::theme::{
    hex_rgb, is_christmas_preset, lerp_color, preset_palette, with_alpha, Palette,
};
use crate::ui::UiBridge;

pub struct JarvisApp {
    ui_bridge: UiBridge,
    dashboard: DashboardHandle,
    telegram: TelegramHandle,

    // Theme & live smooth palette interpolation
    active_preset: String,
    custom_color_active: bool,
    christmas_mode: bool,
    snow_enabled: bool,
    pal_cur: Palette,
    pal_tgt: Palette,

    // Uncapped FPS & animations
    fps: FpsTracker,
    elapsed: f32,
    orb: ChristmasOrbState,
    window_snow: SnowSimulation,
    last_burst_seq: u32,
    entrance_alpha: SmoothValue,

    // Smooth metric bar trackers
    cpu_bar: SmoothValue,
    mem_bar: SmoothValue,
    net_bar: SmoothValue,
    gpu_bar: SmoothValue,
    tmp_bar: SmoothValue,

    // Drop zone smooth hover & marching border
    drop_hover: SmoothValue,
    drop_phase: f32,

    // Sliding panels & drawers
    drawer_anim: SlideAnim,
    content_anim: SlideAnim,
    last_content_seq: u32,

    // Overlays
    setup_st: SetupOverlayState,
    customize_st: CustomizeState,
    remote_st: RemoteOverlayState,
    telegram_st: TelegramOverlayState,
    clipboard_st: ClipboardOverlayState,
    last_clip_text: String,
    last_clip_poll: Instant,
    cam_anim: SlideAnim,
    cam_tex: Option<TextureHandle>,

    // Interactive state
    command_input: String,
    fullscreen: bool,
    autostart_on: bool,
    brief_on: bool,
}

impl JarvisApp {
    pub fn new(
        ui_bridge: UiBridge,
        dashboard: DashboardHandle,
        telegram: TelegramHandle,
    ) -> Self {
        let preset = config_manager::get_ui_theme();
        let mut pal = preset_palette(&preset);
        let mut custom_active = false;
        if let Some(hex) = config_manager::get_ui_color() {
            if let Some(c) = hex_rgb(&hex) {
                pal = pal.with_custom_accent(c);
                custom_active = true;
            }
        }
        let christmas = is_christmas_preset(&preset);
        let autostart_on = check_autostart_enabled();
        let brief_on = config_manager::get_brief_enabled();
        let needs_setup = ui_bridge.needs_setup();

        let mut entrance = SmoothValue::new(0.0, 5.5);
        entrance.target = 1.0;

        let customize_st = CustomizeState::new(&preset, &pal);

        Self {
            ui_bridge,
            dashboard,
            telegram,
            active_preset: preset,
            custom_color_active: custom_active,
            christmas_mode: christmas,
            snow_enabled: christmas,
            pal_cur: pal,
            pal_tgt: pal,
            fps: FpsTracker::new(),
            elapsed: 0.0,
            orb: ChristmasOrbState::new(),
            window_snow: SnowSimulation::new(92, 1080.0, 740.0),
            last_burst_seq: 0,
            entrance_alpha: entrance,
            cpu_bar: SmoothValue::new(0.0, 7.5),
            mem_bar: SmoothValue::new(0.0, 7.5),
            net_bar: SmoothValue::new(0.0, 7.5),
            gpu_bar: SmoothValue::new(0.0, 7.5),
            tmp_bar: SmoothValue::new(0.0, 7.5),
            drop_hover: SmoothValue::new(0.0, 10.0),
            drop_phase: 0.0,
            drawer_anim: SlideAnim::new(0.24),
            content_anim: SlideAnim::new(0.26),
            last_content_seq: 0,
            setup_st: SetupOverlayState::new(needs_setup),
            customize_st,
            remote_st: RemoteOverlayState::new(),
            telegram_st: TelegramOverlayState::new(),
            clipboard_st: ClipboardOverlayState::new(),
            last_clip_text: String::new(),
            last_clip_poll: Instant::now(),
            cam_anim: SlideAnim::new(0.22),
            cam_tex: None,
            command_input: String::new(),
            fullscreen: false,
            autostart_on,
            brief_on,
        }
    }

    fn apply_egui_visuals(&self, ctx: &Context) {
        let mut vis = egui::Visuals::dark();
        vis.panel_fill = self.pal_cur.bg;
        vis.window_fill = self.pal_cur.dark;
        vis.extreme_bg_color = self.pal_cur.dark;
        vis.faint_bg_color = self.pal_cur.panel2;
        vis.widgets.noninteractive.bg_fill = self.pal_cur.panel;
        vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.pal_cur.text);
        vis.widgets.inactive.bg_fill = self.pal_cur.panel2;
        vis.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.pal_cur.border);
        vis.widgets.hovered.bg_fill = self.pal_cur.pri_gho;
        vis.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, self.pal_cur.pri);
        vis.widgets.active.bg_fill = self.pal_cur.pri_gho;
        vis.widgets.active.bg_stroke = Stroke::new(1.4_f32, self.pal_cur.acc);
        vis.selection.bg_fill = with_alpha(self.pal_cur.pri, 95);
        ctx.set_visuals(vis);
    }

    fn send_command(&mut self) {
        let txt = self.command_input.trim().to_string();
        if txt.is_empty() {
            return;
        }
        self.command_input.clear();
        self.ui_bridge.write_log(&format!("You: {txt}"));
        self.ui_bridge.send_text_command(txt);
    }

    fn poll_clipboard(&mut self) {
        if self.last_clip_poll.elapsed().as_millis() < 900 {
            return;
        }
        self.last_clip_poll = Instant::now();
        if let Ok(mut cb) = arboard::Clipboard::new() {
            if let Ok(txt) = cb.get_text() {
                let t = txt.trim().to_string();
                if !t.is_empty() && t.len() >= 12 && t != self.last_clip_text {
                    if !self.last_clip_text.is_empty() {
                        self.clipboard_st.trigger(t.clone());
                    }
                    self.last_clip_text = t;
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        ctx.input(|i| {
            if i.key_pressed(Key::F4) {
                let next = !self.ui_bridge.is_muted();
                self.ui_bridge.set_muted(next);
            }
            if i.key_pressed(Key::F11) {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            if i.key_pressed(Key::Escape) {
                if self.customize_st.anim.open {
                    self.customize_st.anim.set_open(false);
                } else if self.remote_st.anim.open {
                    self.remote_st.anim.set_open(false);
                } else if self.telegram_st.anim.open {
                    self.telegram_st.anim.set_open(false);
                } else if self.drawer_anim.open {
                    self.drawer_anim.set_open(false);
                } else {
                    self.ui_bridge.trigger_interrupt();
                }
            }
        });
    }

    fn draw_metric_bar(&self, ui: &mut egui::Ui, label: &str, pct: f32, text: &str, base_col: Color32) {
        let pal = &self.pal_cur;
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, Rounding::same(5.0), pal.panel2);
        p.rect_stroke(rect, Rounding::same(5.0), Stroke::new(1.0_f32, pal.border_a));

        let bar_col = if pct > 85.0 {
            pal.red
        } else if pct > 65.0 {
            pal.acc
        } else {
            base_col
        };

        p.text(
            pos2(rect.left() + 8.0, rect.top() + 12.0),
            Align2::LEFT_CENTER,
            label,
            FontId::monospace(9.5),
            pal.text_dim,
        );
        p.text(
            pos2(rect.right() - 8.0, rect.top() + 12.0),
            Align2::RIGHT_CENTER,
            text,
            FontId::monospace(10.5),
            if text == "--" { pal.text_dim } else { bar_col },
        );

        let track = Rect::from_min_size(
            pos2(rect.left() + 7.0, rect.bottom() - 10.0),
            vec2((rect.width() - 14.0).max(4.0), 5.0),
        );
        p.rect_filled(track, Rounding::same(2.5), pal.bar_bg);

        let fill_w = track.width() * (pct / 100.0).clamp(0.0, 1.0);
        if fill_w > 1.0 {
            let fill = Rect::from_min_size(track.min, vec2(fill_w, track.height()));
            p.rect_filled(fill, Rounding::same(2.5), bar_col);
            // Soft festive top highlight sheen
            let sheen = Rect::from_min_size(
                track.min + vec2(1.0, 0.5),
                vec2((fill_w - 2.0).max(0.0), 1.5),
            );
            p.rect_filled(
                sheen,
                Rounding::same(1.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 80),
            );
        }
    }
}

impl eframe::App for JarvisApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // UNCAPPED FPS: immediately request next frame every tick!
        ctx.request_repaint();

        let dt = self.fps.tick();
        self.elapsed += dt;

        // Smooth palette interpolation on theme switches
        let lerp_t = (1.0 - (-10.0 * dt).exp()).clamp(0.0, 1.0);
        self.pal_cur = self.pal_cur.lerp(&self.pal_tgt, lerp_t);
        self.apply_egui_visuals(ctx);
        self.handle_shortcuts(ctx);
        self.poll_clipboard();

        self.entrance_alpha.step(dt);

        // Sync setup overlay & phone connected flag
        if self.ui_bridge.needs_setup() && !self.setup_st.anim.open {
            self.setup_st.anim.set_open(true);
        }
        if self.ui_bridge.take_phone_connected() {
            self.remote_st.connected = true;
        }

        // Sync camera preview texture
        let (cam_on, cam_bytes) = self.ui_bridge.camera_state();
        self.cam_anim.set_open(cam_on);
        if cam_on {
            if let Some(jpeg) = cam_bytes {
                if let Ok(img) = image::load_from_memory(&jpeg) {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    self.cam_tex = Some(ctx.load_texture(
                        "jarvis_cam",
                        color_img,
                        TextureOptions::LINEAR,
                    ));
                }
            }
        }

        // Step all sliding/fade animators
        self.drawer_anim.step(dt);
        self.content_anim.step(dt);
        self.setup_st.anim.step(dt);
        self.customize_st.anim.step(dt);
        self.remote_st.anim.step(dt);
        self.telegram_st.anim.step(dt);
        self.clipboard_st.anim.step(dt);
        self.cam_anim.step(dt);

        // Check for new content briefing
        let (c_seq, content_payload) = self.ui_bridge.content_snapshot();
        if c_seq != self.last_content_seq {
            self.last_content_seq = c_seq;
            if content_payload.is_some() {
                self.content_anim.set_open(true);
            }
        }

        // Update smooth metric bars
        let snap = self.ui_bridge.metrics();
        self.cpu_bar.target = snap.cpu_percent;
        self.mem_bar.target = snap.mem_percent;
        self.net_bar.target = (snap.net_mb_s * 10.0).min(100.0);
        self.gpu_bar.target = if snap.gpu_percent >= 0.0 {
            snap.gpu_percent
        } else {
            0.0
        };
        self.tmp_bar.target = if snap.cpu_temp_c >= 0.0 {
            snap.cpu_temp_c
        } else {
            0.0
        };
        self.cpu_bar.step(dt);
        self.mem_bar.step(dt);
        self.net_bar.step(dt);
        self.gpu_bar.step(dt);
        self.tmp_bar.step(dt);

        // Handle OS drag-and-drop files onto the window
        ctx.input(|i| {
            if let Some(dropped) = i.raw.dropped_files.first() {
                if let Some(p) = &dropped.path {
                    let s = p.display().to_string();
                    self.ui_bridge.set_current_file(Some(s.clone()));
                    self.ui_bridge.write_log(&format!("SYS: File loaded: {s}"));
                }
            }
        });

        let screen = ctx.screen_rect();
        let speaking = self.ui_bridge.is_speaking();
        let muted = self.ui_bridge.is_muted();
        let hud_state = self.ui_bridge.state();
        let asst_name = self.ui_bridge.assistant_name();
        let audio_rms = self.ui_bridge.audio_rms();

        // Trigger snow vortex & orb stardust burst when speech starts
        let bseq = self.ui_bridge.speaking_burst_seq();
        if bseq != self.last_burst_seq {
            self.last_burst_seq = bseq;
            self.window_snow
                .trigger_vortex(screen.center().x, screen.center().y, 1.3);
            self.orb.trigger_burst(260.0, 240.0, 110.0);
        }

        if self.snow_enabled {
            self.window_snow
                .step(dt, screen.width(), screen.height(), speaking);
        }

        let pal = self.pal_cur;

        // ── 1. TOP GARLAND + HEADER ──────────────────────────────────────────
        let show_garland = self.christmas_mode && self.snow_enabled;
        egui::TopBottomPanel::top("top_chrome")
            .exact_height(if show_garland { 66.0 } else { 48.0 })
            .frame(egui::Frame::none().fill(pal.dark))
            .show(ctx, |ui| {
                if show_garland {
                    let (grect, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 18.0),
                        Sense::hover(),
                    );
                    paint_christmas_garland(ui.painter(), grect, self.elapsed);
                }

                let (hdr_rect, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), 48.0),
                    Sense::hover(),
                );
                let hp = ui.painter().clone();
                hp.rect_filled(hdr_rect, 0.0, pal.dark);

                // Left: MARK XLIX + Quick Controls gear
                let left_rect = Rect::from_min_size(
                    pos2(hdr_rect.left() + 14.0, hdr_rect.top() + 8.0),
                    vec2(170.0, 32.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_rect), |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.label(
                            egui::RichText::new("MARK XLIX")
                                .monospace()
                                .strong()
                                .size(11.0)
                                .color(pal.pri_dim),
                        );
                        ui.add_space(8.0);
                        let gear_btn = egui::Button::new(
                            egui::RichText::new("⚙")
                                .size(14.0)
                                .color(if self.drawer_anim.open {
                                    pal.acc
                                } else {
                                    pal.pri
                                }),
                        )
                        .fill(if self.drawer_anim.open {
                            pal.pri_gho
                        } else {
                            pal.panel2
                        })
                        .stroke(Stroke::new(
                            1.1_f32,
                            if self.drawer_anim.open {
                                pal.pri
                            } else {
                                pal.border_b
                            },
                        ))
                        .min_size(vec2(28.0, 26.0));
                        if ui.add(gear_btn).clicked() {
                            self.drawer_anim.set_open(!self.drawer_anim.open);
                        }
                    });
                });

                // Center: J.A.R.V.I.S title & subtitle
                let spaced: String = asst_name
                    .chars()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(".");
                hp.text(
                    pos2(hdr_rect.center().x, hdr_rect.top() + 17.0),
                    Align2::CENTER_CENTER,
                    spaced,
                    FontId::monospace(18.0),
                    pal.pri,
                );
                hp.text(
                    pos2(hdr_rect.center().x, hdr_rect.top() + 36.0),
                    Align2::CENTER_CENTER,
                    "Just A Rather Very Intelligent System",
                    FontId::monospace(9.5),
                    pal.pri_dim,
                );

                // Right: Live clock + date
                let now = Local::now();
                hp.text(
                    pos2(hdr_rect.right() - 14.0, hdr_rect.top() + 16.0),
                    Align2::RIGHT_CENTER,
                    now.format("%H:%M:%S").to_string(),
                    FontId::monospace(15.0),
                    pal.pri,
                );
                hp.text(
                    pos2(hdr_rect.right() - 14.0, hdr_rect.top() + 35.0),
                    Align2::RIGHT_CENTER,
                    now.format("%a %d %b %Y").to_string(),
                    FontId::monospace(9.5),
                    pal.text_dim,
                );

                hp.line_segment(
                    [hdr_rect.left_bottom(), hdr_rect.right_bottom()],
                    Stroke::new(1.0_f32, pal.border),
                );
            });

        // ── 2. BOTTOM FOOTER WITH LIVE UNCAPPED FPS COUNTER ──────────────────
        egui::TopBottomPanel::bottom("footer")
            .exact_height(24.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.dark)
                    .inner_margin(egui::Margin::symmetric(14.0, 4.0)),
            )
            .show(ctx, |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment(
                    [r.left_top(), r.right_top()],
                    Stroke::new(1.0_f32, pal.border),
                );
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "[F4] Mute  ·  [F11] Fullscreen  ·  {:.0} FPS ({:.1} ms) UNCAPPED",
                            self.fps.fps, self.fps.frame_ms
                        ))
                        .monospace()
                        .size(9.5)
                        .color(pal.text_med),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "v{}  ·  By Cuz0neWasTaken",
                                crate::core::version::APP_VERSION
                            ))
                            .monospace()
                            .size(9.5)
                            .color(pal.pri_dim),
                        );
                    });
                });
            });

        // ── 3. LEFT PANEL (SYS MONITOR) ──────────────────────────────────────
        egui::SidePanel::left("left_panel")
            .exact_width(156.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(pal.dark)
                    .inner_margin(egui::Margin::same(8.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("◈ SYS MONITOR")
                        .monospace()
                        .strong()
                        .size(10.0)
                        .color(pal.pri),
                );
                ui.add_space(6.0);

                self.draw_metric_bar(
                    ui,
                    "CPU",
                    self.cpu_bar.value,
                    &format!("{:.0}%", snap.cpu_percent),
                    pal.pri,
                );
                ui.add_space(5.0);
                self.draw_metric_bar(
                    ui,
                    "MEM",
                    self.mem_bar.value,
                    &format!("{:.0}%", snap.mem_percent),
                    pal.acc,
                );
                ui.add_space(5.0);
                self.draw_metric_bar(
                    ui,
                    "NET",
                    self.net_bar.value,
                    &format!("{:.1}MB/s", snap.net_mb_s),
                    pal.green,
                );
                ui.add_space(5.0);
                self.draw_metric_bar(
                    ui,
                    "GPU",
                    self.gpu_bar.value,
                    &if snap.gpu_percent >= 0.0 {
                        format!("{:.0}%", snap.gpu_percent)
                    } else {
                        "--".into()
                    },
                    pal.acc2,
                );
                ui.add_space(5.0);
                self.draw_metric_bar(
                    ui,
                    "TMP",
                    self.tmp_bar.value,
                    &if snap.cpu_temp_c >= 0.0 {
                        format!("{:.0}°C", snap.cpu_temp_c)
                    } else {
                        "--".into()
                    },
                    pal.pri,
                );

                ui.add_space(8.0);
                egui::Frame::none()
                    .fill(pal.panel2)
                    .stroke(Stroke::new(1.0_f32, pal.border_a))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(format!("UP   {}", snap.uptime))
                                .monospace()
                                .size(10.0)
                                .color(pal.green),
                        );
                        ui.label(
                            egui::RichText::new(format!("PROC {}", snap.process_count))
                                .monospace()
                                .size(10.0)
                                .color(pal.text_med),
                        );
                        ui.label(
                            egui::RichText::new("OS   WIN · RUST")
                                .monospace()
                                .size(10.0)
                                .color(pal.text_med),
                        );
                    });

                ui.add_space(10.0);
                for (txt, col) in [
                    ("AI CORE\nACTIVE", pal.green),
                    ("SEC\nCLEARED", pal.pri),
                    ("PROTOCOL\nXLIX", pal.text_med),
                ] {
                    egui::Frame::none()
                        .fill(pal.panel2)
                        .stroke(Stroke::new(1.0_f32, pal.border_a))
                        .rounding(Rounding::same(4.0))
                        .inner_margin(egui::Margin::symmetric(6.0, 6.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(txt)
                                        .monospace()
                                        .strong()
                                        .size(9.5)
                                        .color(col),
                                );
                            });
                        });
                    ui.add_space(6.0);
                }

                let r = ui.max_rect();
                ui.painter().line_segment(
                    [r.right_top(), r.right_bottom()],
                    Stroke::new(1.0_f32, pal.border),
                );
            });

        // ── 4. RIGHT PANEL (ACTIVITY LOG, DROP ZONE, INPUT, CONTROLS) ────────
        egui::SidePanel::right("right_panel")
            .exact_width(336.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(pal.dark)
                    .inner_margin(egui::Margin::same(10.0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [panel_rect.left_top(), panel_rect.left_bottom()],
                    Stroke::new(1.0_f32, pal.border),
                );

                // Bottom controls docked cleanly first so Activity Log takes remaining height
                egui::TopBottomPanel::bottom("right_bottom_controls")
                    .frame(egui::Frame::none().fill(pal.dark))
                    .show_inside(ui, |ui| {
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("▸ FILE UPLOAD")
                                .monospace()
                                .strong()
                                .size(9.5)
                                .color(pal.text_med),
                        );
                        ui.add_space(3.0);

                        // Animated Festive FileDropZone
                        let (drect, dresp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 82.0),
                            Sense::click(),
                        );
                        self.drop_hover.target = if dresp.hovered() { 1.0 } else { 0.0 };
                        let hov = self.drop_hover.step(dt);
                        self.drop_phase += dt * 36.0;

                        let dp = ui.painter();
                        dp.rect_filled(
                            drect,
                            Rounding::same(6.0),
                            lerp_color(pal.panel2, pal.pri_gho, hov * 0.45),
                        );
                        dp.rect_stroke(
                            drect,
                            Rounding::same(6.0),
                            Stroke::new(
                                1.2 + hov * 0.6,
                                lerp_color(pal.border_a, pal.pri, hov),
                            ),
                        );
                        if self.christmas_mode {
                            draw_snow_cap(dp, drect, 4.5, 190);
                            draw_snowflake(
                                dp,
                                drect.left_top() + vec2(18.0, 22.0),
                                6.5,
                                self.elapsed * 0.6,
                                150,
                                pal.text,
                                0,
                                2,
                            );
                            draw_snowflake(
                                dp,
                                drect.right_bottom() - vec2(18.0, 18.0),
                                7.5,
                                -self.elapsed * 0.5,
                                140,
                                pal.acc,
                                2,
                                2,
                            );
                        }

                        if let Some(cur_file) = self.ui_bridge.current_file() {
                            let fname = PathBuf::from(&cur_file)
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or(&cur_file)
                                .to_string();
                            dp.text(
                                drect.center() - vec2(0.0, 8.0),
                                Align2::CENTER_CENTER,
                                format!("◈  {fname}"),
                                FontId::monospace(11.0),
                                pal.green,
                            );
                            dp.text(
                                drect.center() + vec2(0.0, 12.0),
                                Align2::CENTER_CENTER,
                                "Click to replace or drop another file",
                                FontId::monospace(9.0),
                                pal.text_dim,
                            );
                        } else {
                            dp.text(
                                drect.center() - vec2(0.0, 14.0),
                                Align2::CENTER_CENTER,
                                "↑",
                                FontId::monospace(18.0),
                                lerp_color(pal.pri, pal.acc, hov),
                            );
                            dp.text(
                                drect.center() + vec2(0.0, 6.0),
                                Align2::CENTER_CENTER,
                                "Drop file here  or  Click to Browse",
                                FontId::monospace(10.5),
                                lerp_color(pal.text_med, Color32::WHITE, hov),
                            );
                            dp.text(
                                drect.center() + vec2(0.0, 22.0),
                                Align2::CENTER_CENTER,
                                "Images · Video · Audio · PDF · Docs · Code · Data",
                                FontId::monospace(8.5),
                                pal.text_dim,
                            );
                        }
                        if dresp.clicked() {
                            if let Some(picked) = rfd::FileDialog::new().pick_file() {
                                let s = picked.display().to_string();
                                self.ui_bridge.set_current_file(Some(s.clone()));
                                self.ui_bridge.write_log(&format!("SYS: File loaded: {s}"));
                            }
                        }

                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("▸ COMMAND INPUT")
                                .monospace()
                                .strong()
                                .size(9.5)
                                .color(pal.text_med),
                        );
                        ui.add_space(3.0);

                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.command_input)
                                    .hint_text("Type a command or question…")
                                    .desired_width(ui.available_width() - 38.0)
                                    .font(FontId::monospace(11.5)),
                            );
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                self.send_command();
                                resp.request_focus();
                            }
                            let send_btn = egui::Button::new(
                                egui::RichText::new("▸").monospace().size(14.0).color(pal.pri),
                            )
                            .fill(pal.panel2)
                            .stroke(Stroke::new(1.0_f32, pal.pri_dim))
                            .min_size(vec2(30.0, 26.0));
                            if ui.add(send_btn).clicked() {
                                self.send_command();
                            }
                        });

                        ui.add_space(6.0);
                        let int_btn = egui::Button::new(
                            egui::RichText::new("×  INTERRUPT  [ESC]")
                                .monospace()
                                .strong()
                                .size(11.0)
                                .color(pal.muted_c),
                        )
                        .fill(pal.pri_gho)
                        .stroke(Stroke::new(1.1_f32, pal.muted_c))
                        .min_size(vec2(ui.available_width(), 32.0));
                        if ui.add(int_btn).clicked() {
                            self.ui_bridge.trigger_interrupt();
                        }

                        ui.add_space(5.0);
                        let (mic_txt, mic_col) = if muted {
                            ("○  MICROPHONE MUTED  [F4]", pal.muted_c)
                        } else {
                            ("●  MICROPHONE ACTIVE", pal.green)
                        };
                        let mic_btn = egui::Button::new(
                            egui::RichText::new(mic_txt)
                                .monospace()
                                .strong()
                                .size(10.5)
                                .color(mic_col),
                        )
                        .fill(pal.panel2)
                        .stroke(Stroke::new(1.0_f32, mic_col))
                        .min_size(vec2(ui.available_width(), 30.0));
                        if ui.add(mic_btn).clicked() {
                            self.ui_bridge.set_muted(!muted);
                        }
                    });

                // Activity Log fills top half of right panel
                ui.label(
                    egui::RichText::new("▸ ACTIVITY LOG")
                        .monospace()
                        .strong()
                        .size(9.5)
                        .color(pal.text_med),
                );
                ui.add_space(4.0);
                egui::Frame::none()
                    .fill(pal.panel)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for line in self.ui_bridge.logs_snapshot() {
                                    let col = if line.starts_with("ERR:") || line.starts_with("NET:") {
                                        pal.red
                                    } else if line.starts_with("SYS:") || line.starts_with('[') {
                                        pal.text_med
                                    } else if line.starts_with("You:") {
                                        pal.white
                                    } else {
                                        pal.pri
                                    };
                                    ui.label(
                                        egui::RichText::new(line)
                                            .monospace()
                                            .size(11.0)
                                            .color(col),
                                    );
                                    ui.add_space(2.0);
                                }
                            });
                    });
            });

        // ── 5. CENTER PANEL: CHRISTMAS SNOW-GLOBE ORB + SLIDING CONTENT PANEL ─
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal.bg))
            .show(ctx, |ui| {
                let avail = ui.available_rect_before_wrap();
                let content_e = self.content_anim.eased();
                let content_h = if content_e > 0.005 {
                    (215.0 * content_e).min(avail.height() * 0.48)
                } else {
                    0.0
                };

                let orb_h = (avail.height() - content_h).max(140.0);
                let (orb_rect, _) = ui.allocate_exact_size(vec2(avail.width(), orb_h), Sense::hover());

                self.orb.step(
                    dt,
                    orb_rect.width(),
                    orb_rect.height(),
                    speaking,
                    muted,
                    audio_rms,
                );
                self.orb.paint(
                    ui.painter(),
                    orb_rect,
                    &pal,
                    &asst_name,
                    speaking,
                    muted,
                    &hud_state,
                    self.christmas_mode,
                );

                // Sliding Briefing / Content Panel
                if content_h > 4.0 {
                    if let Some(payload) = content_payload {
                        let crect = Rect::from_min_size(
                            pos2(avail.left(), orb_rect.bottom()),
                            vec2(avail.width(), content_h),
                        );
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(crect), |ui| {
                            egui::Frame::none()
                                .fill(pal.panel)
                                .stroke(Stroke::new(1.2_f32, pal.border_b))
                                .inner_margin(egui::Margin::same(10.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("◈  {}", payload.title))
                                                .monospace()
                                                .strong()
                                                .size(11.0)
                                                .color(pal.pri),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("DISMISS  ×")
                                                                .monospace()
                                                                .size(9.5)
                                                                .color(pal.text_med),
                                                        )
                                                        .fill(pal.panel2)
                                                        .stroke(Stroke::new(1.0_f32, pal.border)),
                                                    )
                                                    .clicked()
                                                {
                                                    self.content_anim.set_open(false);
                                                }
                                                ui.add_space(8.0);
                                                ui.label(
                                                    egui::RichText::new(&payload.timestamp)
                                                        .monospace()
                                                        .size(9.5)
                                                        .color(pal.text_dim),
                                                );
                                            },
                                        );
                                    });
                                    ui.separator();
                                    egui::ScrollArea::vertical().show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(&payload.text)
                                                .monospace()
                                                .size(11.0)
                                                .color(pal.text),
                                        );
                                    });
                                });
                        });
                    }
                }
            });

        // ── 6. SLIDING QUICK CONTROLS DRAWER ─────────────────────────────────
        if self.drawer_anim.is_visible() {
            let e = self.drawer_anim.eased();
            let top_y = if self.christmas_mode && self.snow_enabled {
                68.0
            } else {
                50.0
            };
            let pos = pos2(12.0, top_y - (1.0 - e) * 26.0);
            let alpha = (255.0 * e) as u8;

            egui::Area::new(egui::Id::new("quick_controls_drawer"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(with_alpha(pal.dark, alpha))
                        .stroke(Stroke::new(1.4_f32, with_alpha(pal.border_b, alpha)))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.set_width(214.0);
                            ui.label(
                                egui::RichText::new("◈ CONTROLS")
                                    .monospace()
                                    .strong()
                                    .size(10.0)
                                    .color(pal.pri),
                            );
                            ui.separator();

                            let drawer_btn = |ui: &mut egui::Ui, label: &str, col: Color32, primary: bool| -> bool {
                                ui.add(
                                    egui::Button::new(
                                        egui::RichText::new(label)
                                            .monospace()
                                            .size(10.5)
                                            .color(col),
                                    )
                                    .fill(if primary { pal.pri_gho } else { pal.panel2 })
                                    .stroke(Stroke::new(1.0_f32,
                                        if primary { pal.pri } else { pal.border },
                                    ))
                                    .min_size(vec2(214.0, 28.0)),
                                )
                                .clicked()
                            };

                            if drawer_btn(ui, "◉  REMOTE CONTROL", pal.pri, true) {
                                self.drawer_anim.set_open(false);
                                let (url, key, qr, manual) = self.dashboard.make_remote_key();
                                self.remote_st.open(url, key, qr, manual);
                            }
                            ui.add_space(4.0);
                            let tg_snap = self.telegram.status_snapshot();
                            let (tg_lbl, tg_col) = if tg_snap.connected {
                                ("●  TELEGRAM REMOTE: ON", pal.green)
                            } else {
                                ("◉  TELEGRAM REMOTE", pal.acc)
                            };
                            if drawer_btn(ui, tg_lbl, tg_col, tg_snap.connected) {
                                self.drawer_anim.set_open(false);
                                if tg_snap.pair_code.is_none() && tg_snap.allowed_chats.is_empty() {
                                    self.telegram.generate_pair_code();
                                }
                                self.telegram_st.open();
                            }
                            ui.add_space(4.0);
                            if drawer_btn(ui, "◈  FULLSCREEN  [F11]", pal.text_med, false) {
                                self.fullscreen = !self.fullscreen;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                                    self.fullscreen,
                                ));
                                self.drawer_anim.set_open(false);
                            }
                            ui.add_space(4.0);
                            if drawer_btn(ui, "◈  CREATE DESKTOP SHORTCUT", pal.text_med, false) {
                                let res = create_desktop_shortcut();
                                self.ui_bridge.write_log(&format!("SYS: {res}"));
                                self.drawer_anim.set_open(false);
                            }
                            ui.add_space(4.0);
                            let auto_lbl = if self.autostart_on {
                                "◉  AUTO-START: ON"
                            } else {
                                "○  AUTO-START: OFF"
                            };
                            if drawer_btn(
                                ui,
                                auto_lbl,
                                if self.autostart_on { pal.green } else { pal.text_med },
                                false,
                            ) {
                                self.autostart_on = !self.autostart_on;
                                set_autostart_enabled(self.autostart_on);
                            }
                            ui.add_space(4.0);
                            if drawer_btn(ui, "⚙  CUSTOMISE ASSISTANT", pal.text_med, false) {
                                self.drawer_anim.set_open(false);
                                self.customize_st.open(
                                    &self.active_preset,
                                    &self.pal_tgt,
                                    self.custom_color_active,
                                );
                            }
                            ui.add_space(4.0);
                            let brief_lbl = if self.brief_on {
                                "★  MORNING BRIEF: ON"
                            } else {
                                "○  MORNING BRIEF: OFF"
                            };
                            if drawer_btn(
                                ui,
                                brief_lbl,
                                if self.brief_on { pal.acc } else { pal.text_med },
                                false,
                            ) {
                                self.brief_on = !self.brief_on;
                                config_manager::save_brief_enabled(self.brief_on);
                            }
                            ui.add_space(4.0);
                            let snow_lbl = if self.snow_enabled {
                                "❄  SNOWFALL: ON"
                            } else {
                                "❄  SNOWFALL: OFF"
                            };
                            if drawer_btn(
                                ui,
                                snow_lbl,
                                if self.snow_enabled { pal.acc2 } else { pal.text_med },
                                false,
                            ) {
                                self.snow_enabled = !self.snow_enabled;
                            }
                        });
                });
        }

        // ── 7. FULL-WINDOW CLICK-THROUGH SNOW OVERLAY ────────────────────────
        if self.snow_enabled {
            let snow_painter = ctx.layer_painter(LayerId::new(
                Order::Middle,
                egui::Id::new("window_snow_overlay"),
            ));
            self.window_snow.render(&snow_painter, screen, false, 0.72);
        }

        // ── 8. ANIMATED OVERLAYS ─────────────────────────────────────────────
        if let Some(prompt) = show_clipboard_panel(ctx, &mut self.clipboard_st, &pal) {
            self.ui_bridge.write_log("You: [Clipboard action]");
            self.ui_bridge.send_text_command(prompt);
        }

        if show_camera_preview(ctx, &mut self.cam_anim, &self.cam_tex, &pal) {
            self.ui_bridge.stop_camera_stream();
        }

        match show_customize_overlay(ctx, &mut self.customize_st, &pal) {
            CustomizeAction::Preview {
                preset,
                palette,
                christmas,
            } => {
                self.active_preset = preset;
                self.pal_tgt = palette;
                self.christmas_mode = christmas;
                self.snow_enabled = christmas;
            }
            CustomizeAction::Apply {
                asst_name,
                user_name,
                preset,
                palette,
                hex,
                is_custom,
                christmas,
            } => {
                config_manager::save_assistant_config(&asst_name, &user_name);
                config_manager::save_ui_theme(&preset, Some(&hex), is_custom);
                self.ui_bridge.set_assistant_name(&asst_name);
                self.active_preset = preset;
                self.custom_color_active = is_custom;
                self.pal_tgt = palette;
                self.christmas_mode = christmas;
                self.snow_enabled = christmas;
                self.ui_bridge.write_log("SYS: Customisation saved.");
            }
            CustomizeAction::Cancel {
                preset,
                palette,
                christmas,
            } => {
                self.active_preset = preset;
                self.pal_tgt = palette;
                self.christmas_mode = christmas;
                self.snow_enabled = christmas;
            }
            CustomizeAction::None => {}
        }

        if show_remote_overlay(ctx, &mut self.remote_st, &pal) {
            let (url, key, qr, manual) = self.dashboard.make_remote_key();
            self.remote_st.open(url, key, qr, manual);
        }

        let tg_status = self.telegram.status_snapshot();
        match show_telegram_overlay(ctx, &mut self.telegram_st, &tg_status, &pal) {
            TelegramOverlayAction::SaveAndConnect { token } => {
                self.telegram.configure(&token, true);
                if tg_status.allowed_chats.is_empty() && tg_status.pair_code.is_none() {
                    self.telegram.generate_pair_code();
                }
            }
            TelegramOverlayAction::ToggleEnabled(en) => {
                self.telegram.configure("", en);
            }
            TelegramOverlayAction::GeneratePairCode => {
                self.telegram.generate_pair_code();
            }
            TelegramOverlayAction::RevokeAllChats => {
                self.telegram.revoke_all_chats();
            }
            TelegramOverlayAction::ClearToken => {
                self.telegram.clear_token();
            }
            TelegramOverlayAction::None => {}
        }

        if let Some(new_key) = show_setup_overlay(ctx, &mut self.setup_st, &pal) {
            config_manager::save_api_key(&new_key);
            self.ui_bridge.clear_setup();
            self.ui_bridge.write_log("SYS: Gemini API key saved.");
        }
    }
}

fn check_autostart_enabled() -> bool {
    let mut cmd = Command::new("reg");
    configure_hidden(&mut cmd);
    cmd.args([
        "query",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        "/v",
        "JARVIS",
    ])
    .output()
    .map(|o| o.status.success())
    .unwrap_or(false)
}

fn set_autostart_enabled(enable: bool) {
    let mut cmd = Command::new("reg");
    configure_hidden(&mut cmd);
    if enable {
        let exe = std::env::current_exe()
            .map(|p| format!("\"{}\"", p.display()))
            .unwrap_or_default();
        let _ = cmd
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "JARVIS",
                "/t",
                "REG_SZ",
                "/d",
                &exe,
                "/f",
            ])
            .output();
    } else {
        let _ = cmd
            .args([
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "JARVIS",
                "/f",
            ])
            .output();
    }
}

fn create_desktop_shortcut() -> String {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "Jarvis.exe".into());
    let lnk = desktop_dir().join("J.A.R.V.I.S.lnk");
    let ps = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.Save()",
        lnk.display().to_string().replace('\'', "''"),
        exe.replace('\'', "''")
    );
    let mut cmd = Command::new("powershell");
    configure_hidden(&mut cmd);
    match cmd
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .output()
    {
        Ok(o) if o.status.success() => format!("Desktop shortcut created at {}", lnk.display()),
        _ => "Could not create desktop shortcut.".to_string(),
    }
}
