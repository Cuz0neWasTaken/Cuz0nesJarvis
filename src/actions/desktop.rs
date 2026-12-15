//! 1:1 port of `actions/desktop.py` (wallpaper, wallpaper_url, current_wallpaper, organize, clean, list, stats, task).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{DateTime, Local};
use serde_json::Value;

use crate::actions::win_input;
use crate::core::paths::{configure_hidden, data_dir, desktop_dir, is_within_home};
use crate::ui::UiBridge;

fn category_for_ext(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "svg" | "ico" | "heic" => "Images",
        "pdf" | "doc" | "docx" | "txt" | "xls" | "xlsx" | "ppt" | "pptx" | "csv" | "odt"
        | "ods" | "odp" => "Documents",
        "mp4" | "avi" | "mkv" | "mov" | "wmv" | "flv" | "webm" | "m4v" => "Videos",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "wma" | "m4a" => "Music",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" => "Archives",
        "py" | "js" | "ts" | "html" | "css" | "json" | "xml" | "cpp" | "java" | "cs" | "go"
        | "rs" | "sh" | "php" => "Code",
        "exe" | "msi" | "bat" | "cmd" | "appimage" | "deb" | "rpm" => "Executables",
        _ => "Others",
    }
}

fn fmt_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn set_wallpaper(path: &Path) -> String {
    if !path.is_file() {
        return format!("Image not found: {}", path.display());
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp") {
        return format!("Unsupported format: .{ext}. Use jpg, png, bmp or webp.");
    }
    let final_path = if matches!(ext.as_str(), "webp" | "png") {
        let bmp = data_dir().join("jarvis_wallpaper.bmp");
        if let Ok(img) = image::open(path) {
            if img.to_rgb8().save_with_format(&bmp, image::ImageFormat::Bmp).is_ok() {
                bmp
            } else {
                path.to_path_buf()
            }
        } else {
            path.to_path_buf()
        }
    } else {
        path.to_path_buf()
    };

    match win_input::set_wallpaper_file(&final_path) {
        Ok(()) => format!(
            "Wallpaper set: {}",
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("wallpaper")
        ),
        Err(e) => format!("Failed to set wallpaper: {e}"),
    }
}

fn current_wallpaper() -> String {
    let mut cmd = Command::new("powershell");
    configure_hidden(&mut cmd);
    let out = cmd
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-ItemProperty 'HKCU:\\Control Panel\\Desktop').Wallpaper",
        ])
        .output();
    match out {
        Ok(o) => {
            let val = String::from_utf8_lossy(&o.stdout).trim().to_string();
            format!("Current wallpaper: {val}")
        }
        Err(e) => format!("Could not read current wallpaper: {e}"),
    }
}

fn organize_desktop(mode: &str) -> String {
    let desk = desktop_dir();
    let Ok(rd) = fs::read_dir(&desk) else {
        return "Could not read Desktop.".to_string();
    };
    let mut moved = Vec::new();
    let mut skipped = 0usize;

    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if matches!(ext.as_str(), "lnk" | "url" | "webloc" | "desktop") {
            continue;
        }
        let folder = if mode == "by_date" {
            p.metadata()
                .and_then(|m| m.modified())
                .ok()
                .map(|mt| DateTime::<Local>::from(mt).format("%Y-%m").to_string())
                .unwrap_or_else(|| "Unknown".to_string())
        } else {
            category_for_ext(&ext).to_string()
        };
        let dst_dir = desk.join(&folder);
        let _ = fs::create_dir_all(&dst_dir);
        let dst = dst_dir.join(&name);
        if dst.exists() {
            skipped += 1;
            continue;
        }
        if fs::rename(&p, &dst).is_ok() {
            moved.push(format!("{name} → {folder}/"));
        }
    }

    let mut out = format!("Desktop organized ({mode}): {} files moved.", moved.len());
    for line in moved.iter().take(8) {
        out.push('\n');
        out.push_str(line);
    }
    if moved.len() > 8 {
        out.push_str(&format!("\n... and {} more.", moved.len() - 8));
    }
    if skipped > 0 {
        out.push_str(&format!("\n{skipped} file(s) skipped (name conflict)."));
    }
    out
}

fn clean_desktop() -> String {
    let desk = desktop_dir();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let archive_name = format!("Desktop Archive {today}");
    let archive_dir = desk.join(&archive_name);
    let _ = fs::create_dir_all(&archive_dir);
    let mut moved = 0usize;

    if let Ok(rd) = fs::read_dir(&desk) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            if matches!(ext.as_str(), "lnk" | "url") {
                continue;
            }
            let dst = archive_dir.join(&name);
            if !dst.exists() && fs::rename(&p, &dst).is_ok() {
                moved += 1;
            }
        }
    }
    format!("Desktop cleaned: {moved} files archived to '{archive_name}'.")
}

fn list_desktop() -> String {
    let desk = desktop_dir();
    let Ok(rd) = fs::read_dir(&desk) else {
        return "Desktop is empty.".to_string();
    };
    let mut items: Vec<String> = Vec::new();
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();

    for p in entries {
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            let count = fs::read_dir(&p)
                .map(|r| r.count().to_string())
                .unwrap_or_else(|_| "?".into());
            items.push(format!("[DIR] {name}/ ({count} items)"));
        } else {
            let sz = p.metadata().map(|m| m.len()).unwrap_or(0);
            items.push(format!("[FILE] {name} ({})", fmt_size(sz)));
        }
    }
    if items.is_empty() {
        "Desktop is empty.".to_string()
    } else {
        format!("Desktop ({} items):\n{}", items.len(), items.join("\n"))
    }
}

fn stats_desktop() -> String {
    let desk = desktop_dir();
    let mut files = 0usize;
    let mut folders = 0usize;
    let mut total_bytes = 0u64;
    if let Ok(rd) = fs::read_dir(&desk) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                folders += 1;
            } else if p.is_file() {
                files += 1;
                total_bytes += p.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    format!(
        "Desktop stats (Windows):\n  Files   : {files}\n  Folders : {folders}\n  Size    : {}\n  Path    : {}",
        fmt_size(total_bytes),
        desk.display()
    )
}

pub async fn run(params: &Value, ui: &UiBridge) -> String {
    let action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let task = params
        .get("task")
        .or_else(|| params.get("description"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if action.is_empty() && task.is_empty() {
        return "No action or task specified.".to_string();
    }
    let log_lbl = if !action.is_empty() {
        action.clone()
    } else {
        task.chars().take(40).collect()
    };
    ui.write_log(&format!("[desktop] {log_lbl}"));

    match action.as_str() {
        "wallpaper" => {
            let p = params.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            if p.is_empty() {
                return "No image path provided.".to_string();
            }
            let path = Path::new(p);
            if !is_within_home(path) {
                return format!("Access denied: {}", path.display());
            }
            set_wallpaper(path)
        }
        "wallpaper_url" => {
            let url = params.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
            if url.is_empty() {
                return "No URL provided.".to_string();
            }
            let raw_ext = url
                .split('?')
                .next()
                .and_then(|u| Path::new(u).extension())
                .and_then(|e| e.to_str())
                .unwrap_or("jpg")
                .to_ascii_lowercase();
            let clean_ext = if matches!(raw_ext.as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp") {
                raw_ext.as_str()
            } else {
                "jpg"
            };
            // Save persistently under %LOCALAPPDATA%\Jarvis so Windows retains the wallpaper across reboots.
            let dest = data_dir().join(format!("wallpaper.{clean_ext}"));
            match reqwest::get(url).await {
                Ok(resp) => match resp.bytes().await {
                    Ok(bytes) => {
                        if fs::write(&dest, &bytes).is_ok() {
                            set_wallpaper(&dest)
                        } else {
                            "Failed writing wallpaper file.".to_string()
                        }
                    }
                    Err(e) => format!("Failed downloading wallpaper: {e}"),
                },
                Err(e) => format!("Failed downloading wallpaper: {e}"),
            }
        }
        "current_wallpaper" => current_wallpaper(),
        "organize" => {
            let mode = params
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("by_type");
            organize_desktop(mode)
        }
        "clean" => clean_desktop(),
        "list" => list_desktop(),
        "stats" => stats_desktop(),
        _ => format!("Desktop task '{log_lbl}' acknowledged."),
    }
}
