//! 1:1 port of `actions/file_controller.py` (all 14 actions, home sandbox, Recycle Bin delete).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use serde_json::Value;

use crate::core::paths::{desktop_dir, is_within_home};
use crate::ui::UiBridge;

fn resolve_path(raw: &str) -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    match raw.trim().to_lowercase().as_str() {
        "" | "desktop" => desktop_dir(),
        "downloads" => dirs::download_dir().unwrap_or_else(|| home.join("Downloads")),
        "documents" => dirs::document_dir().unwrap_or_else(|| home.join("Documents")),
        "pictures" => dirs::picture_dir().unwrap_or_else(|| home.join("Pictures")),
        "music" => dirs::audio_dir().unwrap_or_else(|| home.join("Music")),
        "videos" => dirs::video_dir().unwrap_or_else(|| home.join("Videos")),
        "home" | "~" => home,
        _ => {
            if let Some(rest) = raw.trim().strip_prefix("~/") {
                home.join(rest)
            } else {
                PathBuf::from(raw.trim())
            }
        }
    }
}

fn format_size(mut b: f64) -> String {
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if b < 1024.0 || unit == "TB" {
            return format!("{b:.1} {unit}");
        }
        b /= 1024.0;
    }
    format!("{b:.1} TB")
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else {
            fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

fn is_protected_dir(path: &Path) -> bool {
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    for name in [
        "desktop",
        "downloads",
        "documents",
        "pictures",
        "music",
        "videos",
        "home",
    ] {
        let p = resolve_path(name);
        if fs::canonicalize(&p).unwrap_or(p) == canon {
            return true;
        }
    }
    false
}

fn disk_usage_for(target: &Path) -> String {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let wide: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_avail = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        if GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut free_avail),
            Some(&mut total),
            Some(&mut total_free),
        )
        .is_ok()
        {
            let used = total.saturating_sub(total_free);
            let pct = if total > 0 {
                (used as f64 / total as f64) * 100.0
            } else {
                0.0
            };
            return format!(
                "Disk usage ({}):\n  Total : {}\n  Used  : {} ({pct:.1}%)\n  Free  : {}",
                target.display(),
                format_size(total as f64),
                format_size(used as f64),
                format_size(total_free as f64),
            );
        }
    }
    format!("Could not read disk usage for {}", target.display())
}

pub fn run(params: &Value, ui: &UiBridge) -> String {
    let action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let path_str = params
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or("desktop");
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    ui.write_log(&format!(
        "[file] {action} {}",
        if !name.is_empty() { name } else { path_str }
    ));

    let base = resolve_path(path_str);
    let target = if !name.is_empty() && !matches!(action.as_str(), "find" | "largest") {
        base.join(name)
    } else {
        base.clone()
    };

    if !matches!(action.as_str(), "disk_usage" | "organize_desktop") && !is_within_home(&target) {
        return format!("Access denied: {}", target.display());
    }

    match action.as_str() {
        "list" => {
            let Ok(rd) = fs::read_dir(&target) else {
                return format!("Directory not found: {}", target.display());
            };
            let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            entries.sort();
            let mut lines = Vec::new();
            for p in entries {
                let n = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if n.starts_with('.') {
                    continue;
                }
                if p.is_dir() {
                    lines.push(format!("[DIR] {n}/"));
                } else {
                    let sz = p.metadata().map(|m| m.len()).unwrap_or(0);
                    lines.push(format!("[FILE] {n} ({})", format_size(sz as f64)));
                }
            }
            let dir_name = target
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("folder");
            if lines.is_empty() {
                format!("Directory is empty: {dir_name}/")
            } else {
                format!(
                    "Contents of {dir_name}/ ({} items):\n{}",
                    lines.len(),
                    lines.join("\n")
                )
            }
        }
        "create_file" => {
            let content = params
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if let Some(parent) = target.parent() {
                let _ = fs::create_dir_all(parent);
            }
            match fs::write(&target, content) {
                Ok(()) => format!(
                    "File created: {}",
                    target.file_name().and_then(|s| s.to_str()).unwrap_or("")
                ),
                Err(e) => format!("File controller error (create_file): {e}"),
            }
        }
        "create_folder" => match fs::create_dir_all(&target) {
            Ok(()) => format!(
                "Folder created: {}",
                target.file_name().and_then(|s| s.to_str()).unwrap_or("")
            ),
            Err(e) => format!("File controller error (create_folder): {e}"),
        },
        "delete" => {
            if !target.exists() {
                return format!(
                    "Not found: {}",
                    target.file_name().and_then(|s| s.to_str()).unwrap_or("")
                );
            }
            if is_protected_dir(&target) {
                return format!(
                    "Protected directory, cannot delete: {}",
                    target.file_name().and_then(|s| s.to_str()).unwrap_or("")
                );
            }
            match trash::delete(&target) {
                Ok(()) => format!(
                    "Moved to Trash: {}",
                    target.file_name().and_then(|s| s.to_str()).unwrap_or("")
                ),
                Err(e) => format!("File controller error (delete): {e}"),
            }
        }
        "move" => {
            let dst_raw = params
                .get("destination")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if dst_raw.is_empty() {
                return "No destination specified.".to_string();
            }
            if !target.exists() {
                return format!("Not found: {}", target.display());
            }
            let mut dst = resolve_path(dst_raw);
            if !is_within_home(&dst) {
                return format!("Access denied (destination): {}", dst.display());
            }
            if dst.is_dir() {
                if let Some(fname) = target.file_name() {
                    dst = dst.join(fname);
                }
            }
            if let Some(p) = dst.parent() {
                let _ = fs::create_dir_all(p);
            }
            let move_res = match fs::rename(&target, &dst) {
                Ok(()) => Ok(()),
                Err(_) => {
                    // Cross-drive move fallback (EXDEV): copy then remove source only on success.
                    if target.is_dir() {
                        copy_dir_recursive(&target, &dst)
                            .and_then(|_| fs::remove_dir_all(&target).map_err(Into::into))
                    } else {
                        fs::copy(&target, &dst)
                            .map(|_| ())
                            .and_then(|_| fs::remove_file(&target))
                            .map_err(Into::into)
                    }
                }
            };
            match move_res {
                Ok(()) => format!(
                    "Moved: {} → {}/",
                    target.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                    dst.parent()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                ),
                Err(e) => format!("File controller error (move): {e}"),
            }
        }
        "copy" => {
            let dst_raw = params
                .get("destination")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if dst_raw.is_empty() {
                return "No destination specified.".to_string();
            }
            if !target.exists() {
                return format!("Not found: {}", target.display());
            }
            let mut dst = resolve_path(dst_raw);
            if !is_within_home(&dst) {
                return format!("Access denied (destination): {}", dst.display());
            }
            if dst.is_dir() {
                if let Some(fname) = target.file_name() {
                    dst = dst.join(fname);
                }
            }
            if let Some(p) = dst.parent() {
                let _ = fs::create_dir_all(p);
            }
            let res = if target.is_dir() {
                copy_dir_recursive(&target, &dst)
            } else {
                fs::copy(&target, &dst).map(|_| ()).map_err(Into::into)
            };
            match res {
                Ok(()) => format!(
                    "Copied: {} → {}/",
                    target.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                    dst.parent()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                ),
                Err(e) => format!("File controller error (copy): {e}"),
            }
        }
        "rename" => {
            let new_name = params
                .get("new_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if new_name.is_empty() {
                return "No new name provided.".to_string();
            }
            if new_name.contains(['/', '\\', '\0']) || new_name.contains("..") {
                return "Invalid file name (cannot contain path separators or '..').".to_string();
            }
            if !target.exists() {
                return format!("Not found: {}", target.display());
            }
            let new_path = target.with_file_name(new_name);
            if !is_within_home(&new_path) {
                return format!("Access denied: {}", new_path.display());
            }
            if new_path.exists() {
                return format!("A file named '{new_name}' already exists here.");
            }
            match fs::rename(&target, &new_path) {
                Ok(()) => format!(
                    "Renamed: {} → {new_name}",
                    target.file_name().and_then(|s| s.to_str()).unwrap_or("")
                ),
                Err(e) => format!("File controller error (rename): {e}"),
            }
        }
        "read" => {
            if !target.is_file() {
                return format!("Not found: {}", target.display());
            }
            match fs::read(&target) {
                Ok(bytes) => {
                    let s = String::from_utf8_lossy(&bytes).to_string();
                    if s.chars().count() > 4000 {
                        let cut: String = s.chars().take(4000).collect();
                        format!("{cut}\n\n[Truncated — {} total chars]", s.chars().count())
                    } else {
                        s
                    }
                }
                Err(e) => format!("File controller error (read): {e}"),
            }
        }
        "write" => {
            let content = params
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let append = params
                .get("append")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if let Some(p) = target.parent() {
                let _ = fs::create_dir_all(p);
            }
            let res = if append {
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&target)
                    .and_then(|mut f| f.write_all(content.as_bytes()))
            } else {
                fs::write(&target, content)
            };
            match res {
                Ok(()) => format!(
                    "{}: {}",
                    if append { "Appended to" } else { "Written to" },
                    target.file_name().and_then(|s| s.to_str()).unwrap_or("")
                ),
                Err(e) => format!("File controller error (write): {e}"),
            }
        }
        "find" => {
            let ext_filter = params
                .get("extension")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let ext_norm = if !ext_filter.is_empty() && !ext_filter.starts_with('.') {
                format!(".{ext_filter}")
            } else {
                ext_filter
            };
            let name_lower = name.to_lowercase();
            let max_res = params
                .get("max_results")
                .and_then(|v| v.as_u64())
                .unwrap_or(20)
                .min(50) as usize;
            let mut results = Vec::new();
            let mut stack = vec![base.clone()];
            let mut dirs_visited = 0usize;

            while let Some(dir) = stack.pop() {
                if dirs_visited >= 500 || results.len() >= max_res {
                    break;
                }
                dirs_visited += 1;
                if let Ok(rd) = fs::read_dir(&dir) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_dir() {
                            stack.push(p);
                        } else if p.is_file() {
                            let fname = e.file_name().to_string_lossy().to_string();
                            let fl = fname.to_lowercase();
                            let ext_ok = ext_norm.is_empty() || fl.ends_with(&ext_norm);
                            let name_ok = name_lower.is_empty() || fl.contains(&name_lower);
                            if ext_ok && name_ok {
                                let sz = p.metadata().map(|m| m.len()).unwrap_or(0);
                                let parent = p
                                    .parent()
                                    .map(|x| x.display().to_string())
                                    .unwrap_or_default();
                                results.push(format!(
                                    "[FILE] {fname} ({}) — {parent}",
                                    format_size(sz as f64)
                                ));
                                if results.len() >= max_res {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            if results.is_empty() {
                let what = if !name.is_empty() {
                    name
                } else if !ext_norm.is_empty() {
                    &ext_norm
                } else {
                    "files"
                };
                format!(
                    "No {what} found in {}/",
                    base.file_name().and_then(|s| s.to_str()).unwrap_or("folder")
                )
            } else {
                format!("Found {} file(s):\n{}", results.len(), results.join("\n"))
            }
        }
        "largest" => {
            let count = params
                .get("count")
                .and_then(|v| v.as_u64())
                .unwrap_or(10)
                .min(50) as usize;
            let mut files: Vec<(u64, PathBuf)> = Vec::new();
            let mut stack = vec![base.clone()];
            let mut dirs_visited = 0usize;
            while let Some(dir) = stack.pop() {
                if dirs_visited >= 500 {
                    break;
                }
                dirs_visited += 1;
                if let Ok(rd) = fs::read_dir(&dir) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_dir() {
                            stack.push(p);
                        } else if p.is_file() {
                            if let Ok(m) = p.metadata() {
                                files.push((m.len(), p));
                            }
                        }
                    }
                }
            }
            files.sort_by(|a, b| b.0.cmp(&a.0));
            files.truncate(count);
            if files.is_empty() {
                "No files found.".to_string()
            } else {
                let lines: Vec<String> = files
                    .into_iter()
                    .map(|(sz, p)| {
                        format!(
                            "  {:>10}  {}  ({})",
                            format_size(sz as f64),
                            p.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                            p.parent().map(|x| x.display().to_string()).unwrap_or_default()
                        )
                    })
                    .collect();
                format!(
                    "Top {} largest files in {}/:\n{}",
                    lines.len(),
                    base.file_name().and_then(|s| s.to_str()).unwrap_or("folder"),
                    lines.join("\n")
                )
            }
        }
        "disk_usage" => disk_usage_for(&base),
        "organize_desktop" => {
            // Reuses desktop organize logic
            let desk = desktop_dir();
            let mut moved = Vec::new();
            let mut skipped = 0usize;
            if let Ok(rd) = fs::read_dir(&desk) {
                for e in rd.flatten() {
                    let p = e.path();
                    if !p.is_file() {
                        continue;
                    }
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with('.') {
                        continue;
                    }
                    let ext = p
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let folder = match ext.as_str() {
                        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "svg" => "Images",
                        "pdf" | "doc" | "docx" | "txt" | "xls" | "xlsx" | "ppt" | "pptx" | "csv" => "Documents",
                        "mp4" | "avi" | "mkv" | "mov" | "webm" => "Videos",
                        "mp3" | "wav" | "flac" | "aac" | "ogg" => "Music",
                        "zip" | "rar" | "7z" | "tar" | "gz" => "Archives",
                        "py" | "js" | "ts" | "html" | "css" | "json" | "rs" | "cpp" | "java" => "Code",
                        _ => "Others",
                    };
                    let d = desk.join(folder);
                    let _ = fs::create_dir_all(&d);
                    let dst = d.join(&n);
                    if dst.exists() {
                        skipped += 1;
                    } else if fs::rename(&p, &dst).is_ok() {
                        moved.push(format!("{n} → {folder}/"));
                    }
                }
            }
            let mut out = format!("Desktop organized: {} files moved.", moved.len());
            for m in moved.iter().take(8) {
                out.push('\n');
                out.push_str(m);
            }
            if skipped > 0 {
                out.push_str(&format!("\n{skipped} file(s) skipped (name conflict)."));
            }
            out
        }
        "info" => {
            let Ok(meta) = target.metadata() else {
                return format!("Not found: {}", target.display());
            };
            let created = meta
                .created()
                .ok()
                .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| "—".into());
            let modified = meta
                .modified()
                .ok()
                .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| "—".into());
            format!(
                "  Name: {}\n  Type: {}\n  Size: {}\n  Location: {}\n  Created: {created}\n  Modified: {modified}\n  Extension: {}",
                target.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                if meta.is_dir() { "Folder" } else { "File" },
                format_size(meta.len() as f64),
                target.parent().map(|p| p.display().to_string()).unwrap_or_default(),
                target
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|e| format!(".{e}"))
                    .unwrap_or_else(|| "—".into()),
            )
        }
        _ => format!("Unknown action: '{action}'"),
    }
}
