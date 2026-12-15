//! Mandatory Silent Pre-Launch Auto-Updater.
//!
//! Rules:
//! - Runs strictly BEFORE opening the main JARVIS window.
//! - NEVER prompts the user Yes/No to update.
//! - NEVER checks or updates while JARVIS is already open.
//! - If a newer `vX.Y.Z` GitHub release exists, shows a minimal borderless
//!   Christmas splash progress bar while downloading + verifying SHA-256,
//!   atomically swaps `Jarvis.exe`, spawns the updated binary with `--post-update`,
//!   and exits immediately so JARVIS only opens once the update is complete!

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    Arc, Mutex,
};
use std::time::Duration;

use eframe::egui;
use futures_util::StreamExt;
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::core::version::{APP_VERSION, EXE_ASSET, GITHUB_REPO};
use crate::memory::config_manager;

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub notes: String,
}

/// `'v1.2.3'` -> `Some((1, 2, 3, 0))`. Non-version tags like `'Jarvis'` -> `None`.
pub fn parse_version(tag: &str) -> Option<(u64, u64, u64, u64)> {
    let re = Regex::new(r"^[vV]?(\d+(?:\.\d+){0,3})$").ok()?;
    let caps = re.captures(tag.trim())?;
    let mut parts: Vec<u64> = caps
        .get(1)?
        .as_str()
        .split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    while parts.len() < 4 {
        parts.push(0);
    }
    Some((parts[0], parts[1], parts[2], parts[3]))
}

/// Turn a GitHub `/releases/latest` JSON payload into an `UpdateInfo`, or `None`.
pub fn pick_update(release: &Value, current: &str, asset_name: &str) -> Option<UpdateInfo> {
    let tag = release.get("tag_name")?.as_str()?;
    let latest = parse_version(tag)?;
    let cur = parse_version(current)?;
    if latest <= cur {
        return None;
    }
    let assets = release.get("assets")?.as_array()?;
    for asset in assets {
        if asset.get("name").and_then(|v| v.as_str()) != Some(asset_name) {
            continue;
        }
        let digest = asset.get("digest").and_then(|v| v.as_str()).unwrap_or("");
        let url = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !digest.starts_with("sha256:") || !url.starts_with("https://") {
            return None;
        }
        let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let notes = release
            .get("body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .chars()
            .take(600)
            .collect::<String>();
        return Some(UpdateInfo {
            version: tag.trim_start_matches(['v', 'V']).to_string(),
            url: url.to_string(),
            sha256: digest[7..].to_lowercase(),
            size,
            notes,
        });
    }
    None
}

/// Atomically replace `current` executable with `new_file` (safe rollback on error).
/// On Windows, a running `.exe` can be renamed to `.old` even while executing.
pub fn swap_exe(current: &Path, new_file: &Path) -> anyhow::Result<()> {
    let mut old_name = current.as_os_str().to_os_string();
    old_name.push(".old");
    let old = PathBuf::from(old_name);
    let _ = fs::remove_file(&old);

    fs::rename(current, &old)?;
    if let Err(e) = fs::rename(new_file, current) {
        let _ = fs::rename(&old, current);
        return Err(e.into());
    }
    Ok(())
}

/// Remove leftover `.old` / `.new` binaries in a background retry thread after launch.
pub fn cleanup_old_binaries() {
    let Ok(current) = std::env::current_exe() else {
        return;
    };
    let mut old_s = current.as_os_str().to_os_string();
    old_s.push(".old");
    let old = PathBuf::from(old_s);

    let mut new_s = current.as_os_str().to_os_string();
    new_s.push(".new");
    let new_p = PathBuf::from(new_s);

    std::thread::spawn(move || {
        for _ in 0..30 {
            let r1 = !old.exists() || fs::remove_file(&old).is_ok();
            let r2 = !new_p.exists() || fs::remove_file(&new_p).is_ok();
            if r1 && r2 {
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Query GitHub `/releases/latest` synchronously with a quick timeout so offline startup is snappy.
pub fn check_latest_sync() -> Option<UpdateInfo> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    rt.block_on(async {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(8))
            .user_agent(format!("JARVIS/{APP_VERSION}"))
            .build()
            .ok()?;
        let resp = client
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let body: Value = resp.json().await.ok()?;
        pick_update(&body, APP_VERSION, EXE_ASSET)
    })
}

/// Download `update` to `dest`, verifying exact byte count and SHA-256 digest.
pub async fn download_verified(
    update: &UpdateInfo,
    dest: &Path,
    progress_pct: Arc<AtomicU8>,
) -> anyhow::Result<()> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .user_agent(format!("JARVIS/{APP_VERSION}"))
        .build()?;

    let resp = client.get(&update.url).send().await?.error_for_status()?;
    let mut stream = resp.bytes_stream();
    let mut file = File::create(dest)?;
    let mut hasher = Sha256::new();
    let mut done: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        file.write_all(&bytes)?;
        hasher.update(&bytes);
        done += bytes.len() as u64;
        if update.size > 0 {
            let pct = ((done.saturating_mul(100)) / update.size).min(100) as u8;
            progress_pct.store(pct, Ordering::Relaxed);
        }
    }
    file.flush()?;
    drop(file);

    let actual_sha = hex::encode(hasher.finalize());
    if (update.size > 0 && done != update.size) || actual_sha != update.sha256 {
        let _ = fs::remove_file(dest);
        anyhow::bail!(
            "checksum or size mismatch (got {done} bytes / {actual_sha}, expected {} / {})",
            update.size,
            update.sha256
        );
    }
    progress_pct.store(100, Ordering::Relaxed);
    Ok(())
}

/// Pre-launch silent auto-update gate.
///
/// Returns `true` if an update was installed and the new executable was spawned
/// (caller MUST exit immediately without opening JARVIS).
/// Returns `false` if already up-to-date, offline, disabled, or `--post-update`.
pub fn run_prelaunch_auto_update(skip_check: bool) -> bool {
    cleanup_old_binaries();

    if skip_check || !config_manager::check_updates_enabled() {
        return false;
    }

    let Some(update) = check_latest_sync() else {
        return false;
    };

    let Ok(current_exe) = std::env::current_exe() else {
        return false;
    };

    // Perform silent download + SHA-256 verification + swap while showing a sleek
    // minimal festive splash (zero prompts, zero buttons — closes automatically).
    let pct = Arc::new(AtomicU8::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let succeeded = Arc::new(AtomicBool::new(false));
    let status_msg = Arc::new(Mutex::new(format!(
        "Updating J.A.R.V.I.S to v{}…",
        update.version
    )));

    let pct_bg = pct.clone();
    let done_bg = done.clone();
    let succ_bg = succeeded.clone();
    let msg_bg = status_msg.clone();
    let upd_bg = update.clone();
    let cur_bg = current_exe.clone();

    std::thread::spawn(move || {
        let mut new_s = cur_bg.as_os_str().to_os_string();
        new_s.push(".new");
        let new_exe = PathBuf::from(new_s);

        let result: anyhow::Result<()> = (|| {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(download_verified(&upd_bg, &new_exe, pct_bg.clone()))?;
            if let Ok(mut s) = msg_bg.lock() {
                *s = format!("Installing v{} & restarting…", upd_bg.version);
            }
            swap_exe(&cur_bg, &new_exe)?;
            Ok(())
        })();

        match result {
            Ok(()) => {
                succ_bg.store(true, Ordering::SeqCst);
            }
            Err(e) => {
                let _ = fs::remove_file(&new_exe);
                if let Ok(mut s) = msg_bg.lock() {
                    *s = format!("Update skipped: {e}");
                }
            }
        }
        done_bg.store(true, Ordering::SeqCst);
    });

    // Show lightweight borderless splash until background download+swap finishes.
    let splash_opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([420.0, 148.0])
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_title("J.A.R.V.I.S — Updating"),
        vsync: false,
        ..Default::default()
    };

    let splash_app = UpdateSplashApp {
        version: update.version.clone(),
        pct: pct.clone(),
        done: done.clone(),
        status: status_msg.clone(),
        display_pct: 0.0,
        start_t: std::time::Instant::now(),
    };

    if eframe::run_native(
        "JARVIS Updater",
        splash_opts,
        Box::new(|_cc| Ok(Box::new(splash_app))),
    )
    .is_err()
    {
        // Headless fallback: wait synchronously for the background thread.
        while !done.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    if succeeded.load(Ordering::SeqCst) {
        // Launch the newly swapped binary with `--post-update` so it opens immediately.
        let _ = Command::new(&current_exe).arg("--post-update").spawn();
        return true;
    }

    false
}

struct UpdateSplashApp {
    version: String,
    pct: Arc<AtomicU8>,
    done: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
    display_pct: f32,
    start_t: std::time::Instant,
}

impl eframe::App for UpdateSplashApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        ctx.request_repaint();

        let target = self.pct.load(Ordering::Relaxed) as f32;
        self.display_pct += (target - self.display_pct) * 0.14;
        let elapsed = self.start_t.elapsed().as_secs_f32();

        let panel_frame = egui::Frame::none()
            .fill(egui::Color32::from_rgb(6, 15, 12))
            .stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(255, 77, 94)))
            .rounding(egui::Rounding::same(10.0))
            .inner_margin(egui::Margin::same(20.0));

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ctx, |ui| {
                // Subtle animated snow dots across the splash card
                let rect = ui.max_rect();
                let painter = ui.painter();
                for i in 0..18 {
                    let fi = i as f32;
                    let x = rect.left()
                        + ((fi * 73.1 + elapsed * (18.0 + (fi % 5.0) * 6.0))
                            % rect.width().max(1.0));
                    let y = rect.top()
                        + ((fi * 41.7 + elapsed * (22.0 + (fi % 4.0) * 8.0))
                            % rect.height().max(1.0));
                    painter.circle_filled(
                        egui::pos2(x, y),
                        1.2 + (fi % 3.0) * 0.5,
                        egui::Color32::from_rgba_unmultiplied(235, 248, 255, 110),
                    );
                }

                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("❄  J.A.R.V.I.S  AUTO-UPDATE  ❄")
                            .monospace()
                            .strong()
                            .size(15.0)
                            .color(egui::Color32::from_rgb(255, 209, 102)),
                    );
                    ui.add_space(8.0);
                    let msg = self
                        .status
                        .lock()
                        .map(|s| s.clone())
                        .unwrap_or_else(|_| format!("Updating to v{}…", self.version));
                    ui.label(
                        egui::RichText::new(msg)
                            .monospace()
                            .size(12.0)
                            .color(egui::Color32::from_rgb(235, 249, 255)),
                    );
                    ui.add_space(14.0);

                    let bar_w = rect.width() - 40.0;
                    let (bar_rect, _) = ui.allocate_exact_size(
                        egui::vec2(bar_w.max(120.0), 12.0),
                        egui::Sense::hover(),
                    );
                    let p = ui.painter();
                    p.rect_filled(
                        bar_rect,
                        6.0,
                        egui::Color32::from_rgb(13, 34, 28),
                    );
                    let fill_w = (bar_rect.width() * (self.display_pct / 100.0).clamp(0.0, 1.0))
                        .max(8.0);
                    let fill_rect = egui::Rect::from_min_size(
                        bar_rect.min,
                        egui::vec2(fill_w, bar_rect.height()),
                    );
                    p.rect_filled(
                        fill_rect,
                        6.0,
                        egui::Color32::from_rgb(255, 77, 94),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("{:.0}%", self.display_pct))
                            .monospace()
                            .size(11.0)
                            .color(egui::Color32::from_rgb(159, 212, 200)),
                    );
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_parse_version() {
        assert_eq!(parse_version("v1.0.1"), Some((1, 0, 1, 0)));
        assert_eq!(parse_version("2.0.0"), Some((2, 0, 0, 0)));
        assert_eq!(parse_version("V1.2.3.4"), Some((1, 2, 3, 4)));
        assert_eq!(parse_version("Jarvis"), None);
        assert_eq!(parse_version("JarvisV2"), None);
    }

    #[test]
    fn test_pick_update_valid_and_newer() {
        let rel = json!({
            "tag_name": "v2.1.0",
            "body": "Holiday update!",
            "assets": [{
                "name": "Jarvis.exe",
                "size": 12345,
                "digest": "sha256:abcdef0123456789",
                "browser_download_url": "https://github.com/Cuz0neWasTaken/Cuz0nesJarvis/releases/download/v2.1.0/Jarvis.exe"
            }]
        });
        let u = pick_update(&rel, "2.0.0", "Jarvis.exe").expect("should pick newer release");
        assert_eq!(u.version, "2.1.0");
        assert_eq!(u.sha256, "abcdef0123456789");
        assert_eq!(u.size, 12345);
        assert!(pick_update(&rel, "2.1.0", "Jarvis.exe").is_none());
        assert!(pick_update(&rel, "2.2.0", "Jarvis.exe").is_none());
    }

    #[test]
    fn test_swap_exe_atomic() {
        let dir = std::env::temp_dir().join("jarvis_swap_test");
        let _ = fs::create_dir_all(&dir);
        let cur = dir.join("Jarvis.exe");
        let new_f = dir.join("Jarvis.exe.new");
        fs::write(&cur, b"old_v1").unwrap();
        fs::write(&new_f, b"new_v2").unwrap();
        swap_exe(&cur, &new_f).unwrap();
        assert_eq!(fs::read(&cur).unwrap(), b"new_v2");
        assert!(!new_f.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_swap_exe_rollback_on_missing_new() {
        let dir = std::env::temp_dir().join("jarvis_swap_rollback_test");
        let _ = fs::create_dir_all(&dir);
        let cur = dir.join("Jarvis.exe");
        let missing = dir.join("does_not_exist.new");
        fs::write(&cur, b"working_v1").unwrap();
        let _ = fs::remove_file(&missing);
        assert!(swap_exe(&cur, &missing).is_err());
        // Original binary must be restored intact!
        assert_eq!(fs::read(&cur).unwrap(), b"working_v1");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_prelaunch_skip_flag() {
        // `--post-update` passes skip_check=true and must immediately proceed to launch.
        assert!(!run_prelaunch_auto_update(true));
    }
}
