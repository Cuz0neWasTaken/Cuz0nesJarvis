//! J.A.R.V.I.S — Uncapped-FPS Rust AI Assistant
//!
//! Startup Lifecycle:
//! 1. Handle CLI flags (`--selftest`, `--scheduled-game-update`, `--run-reminder <msg>`).
//! 2. Migrate any legacy config/memory files from executable folder to `%LOCALAPPDATA%\Jarvis`.
//! 3. **SILENT PRE-LAUNCH AUTO-UPDATER GATE**:
//!    - Checks GitHub `/releases/latest` BEFORE opening JARVIS.
//!    - Never asks the user Yes/No.
//!    - Never updates while JARVIS is open.
//!    - If a newer release exists, downloads + verifies SHA-256 + atomically swaps `Jarvis.exe`,
//!      spawns the newly updated executable (`--post-update`), and exits immediately.
//! 4. Launches Tokio backend (Axum Dashboard + Gemini Live + Live System Metrics) and
//!    opens the Uncapped-FPS GPU `eframe::run_native` (`vsync: false`) Christmas UI!

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]

mod actions;
mod core;
mod dashboard;
mod memory;
mod telegram;
mod ui;

use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use tokio::sync::mpsc;

use crate::actions::system_monitor::LiveMetricsSampler;
use crate::core::paths;
use crate::core::updater;
use crate::core::version::{APP_VERSION, DEFAULT_PROMPT, GITHUB_REPO};
use crate::dashboard::server::DashboardHandle;
use crate::telegram::TelegramHandle;
use crate::ui::app::JarvisApp;
use crate::ui::UiBridge;

const ICON_BYTES: &[u8] = include_bytes!("../assets/config/jarvis.ico");

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(ICON_BYTES).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    })
}

fn run_selftest() -> i32 {
    // Verify embedded resources, updater version parsing, AES-256-CBC crypto,
    // theme presets, and all 22 Gemini Live tool declarations.
    let mut failures = 0;

    if DEFAULT_PROMPT.len() < 100 {
        eprintln!("FAIL: embedded prompt.txt missing/short");
        failures += 1;
    }
    if ICON_BYTES.len() < 100 {
        eprintln!("FAIL: embedded jarvis.ico missing/short");
        failures += 1;
    }
    if updater::parse_version(&format!("v{APP_VERSION}")).is_none() {
        eprintln!("FAIL: APP_VERSION '{APP_VERSION}' did not parse");
        failures += 1;
    }
    let tools = core::gemini_live::tool_declarations();
    let count = tools.as_array().map(|a| a.len()).unwrap_or(0);
    if count != 24 {
        eprintln!("FAIL: expected 24 tool declarations, got {count}");
        failures += 1;
    }
    let key = dashboard::server::derive_aes_key("TEST99");
    if key.len() != 32 {
        eprintln!("FAIL: AES key derivation failed");
        failures += 1;
    }
    let _pal = ui::theme::preset_palette("classic_jarvis");
    let _red_pal = ui::theme::Palette::lock_in_red();
    let _snap = actions::system_monitor::get_system_status_json();
    if telegram::bot::parse_pair_command("/pair 123456") != Some("123456") {
        eprintln!("FAIL: telegram pair parser failed");
        failures += 1;
    }
    if !actions::lock_in_mode::is_enter_lock_in("Jarvis, enter lock in mode.") {
        eprintln!("FAIL: lock_in_mode parser failed");
        failures += 1;
    }

    println!(
        "selftest: JARVIS Rust v{APP_VERSION} ({GITHUB_REPO}) — 24 tools, lock-in mode, classic+christmas UI, updater, dashboard, telegram OK ({failures} failure(s))"
    );
    if failures == 0 { 0 } else { 1 }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.first().map(|s| s.as_str()) == Some("--selftest") {
        std::process::exit(run_selftest());
    }

    if args.first().map(|s| s.as_str()) == Some("--run-reminder") {
        let msg = args.get(1).cloned().unwrap_or_else(|| "Reminder".into());
        actions::reminder::fire_reminder_notification(&msg);
        return;
    }

    if args.first().map(|s| s.as_str()) == Some("--scheduled-game-update") {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let (tx, _rx) = mpsc::unbounded_channel();
        let (itx, _irx) = mpsc::unbounded_channel();
        let ui_b = UiBridge::new(tx, itx);
        let speak: Arc<dyn Fn(String) + Send + Sync> = Arc::new(|_| {});
        let out = rt.block_on(actions::game_updater::run(
            &serde_json::json!({"action": "update", "platform": "both"}),
            &ui_b,
            speak,
        ));
        println!("{out}");
        return;
    }

    // 1. Migrate legacy config/memory into %LOCALAPPDATA%\Jarvis
    paths::migrate_old_data();

    // 2. SILENT PRE-LAUNCH AUTO-UPDATER GATE
    //    Runs strictly BEFORE JARVIS opens; if an update installs, it launches the new
    //    Jarvis.exe with `--post-update` and we exit immediately!
    let post_update = args.iter().any(|a| a == "--post-update");
    if updater::run_prelaunch_auto_update(post_update) {
        std::process::exit(0);
    }

    // 3. Spin up Tokio background engine (Metrics + Axum Dashboard + Telegram Remote + Gemini Live)
    let (text_tx, text_rx) = mpsc::unbounded_channel::<String>();
    let (int_tx, int_rx) = mpsc::unbounded_channel::<()>();
    let ui_bridge = UiBridge::new(text_tx, int_tx);
    let dashboard = DashboardHandle::new(ui_bridge.clone());
    let telegram = TelegramHandle::new(ui_bridge.clone());

    ui_bridge.write_log(&format!(
        "SYS: J.A.R.V.I.S v{APP_VERSION} (Rust GPU Uncapped-FPS) ready."
    ));

    // Background system metrics thread (1.5s cadence, zero UI stall)
    {
        let ui_m = ui_bridge.clone();
        std::thread::spawn(move || {
            let mut sampler = LiveMetricsSampler::new();
            loop {
                let snap = sampler.sample();
                ui_m.update_metrics(snap);
                std::thread::sleep(Duration::from_millis(1500));
            }
        });
    }

    // Background Tokio runtime for Axum Dashboard + Telegram Remote + Gemini Live
    {
        let ui_bg = ui_bridge.clone();
        let dash_bg = dashboard.clone();
        let tg_bg = telegram.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("Failed creating Tokio runtime");
            rt.block_on(async move {
                let dash_srv = dash_bg.clone();
                tokio::spawn(async move {
                    dash_srv.serve().await;
                });
                let tg_srv = tg_bg.clone();
                tokio::spawn(async move {
                    tg_srv.serve().await;
                });
                core::gemini_live::run_jarvis_live_loop(ui_bg, dash_bg, tg_bg, text_rx, int_rx)
                    .await;
            });
        });
    }

    // 4. Launch Uncapped-FPS GPU Window (`vsync: false`!)
    let mut vp = egui::ViewportBuilder::default()
        .with_title("J.A.R.V.I.S")
        .with_inner_size([1080.0, 740.0])
        .with_min_inner_size([820.0, 580.0]);
    if let Some(icon) = load_window_icon() {
        vp = vp.with_icon(icon);
    }

    let native_opts = eframe::NativeOptions {
        viewport: vp,
        vsync: false, // TRUE UNCAPPED FPS!
        ..Default::default()
    };

    let demo_christmas = args.iter().any(|a| a == "--demo-christmas");
    let demo_lockin = args.iter().any(|a| a == "--demo-lockin");
    if demo_lockin {
        ui_bridge.set_lock_in_mode(true);
    }
    let mut app = JarvisApp::new(ui_bridge, dashboard, telegram);
    if demo_christmas {
        app.set_christmas_preview(true);
    }
    let _ = eframe::run_native(
        "J.A.R.V.I.S",
        native_opts,
        Box::new(|_cc| Ok(Box::new(app))),
    );
}
