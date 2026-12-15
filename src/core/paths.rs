//! Canonical data & resource directory resolution matching Python `core/paths.py`.
//!
//! User data lives in `%LOCALAPPDATA%\Jarvis` on Windows so settings, API keys,
//! and long-term memory survive automatic binary updates.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Apply `CREATE_NO_WINDOW` on Windows so background subprocesses never flash a console.
pub fn configure_hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Apply `CREATE_NO_WINDOW` on tokio async commands as well.
pub fn configure_hidden_tokio(cmd: &mut tokio::process::Command) -> &mut tokio::process::Command {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Persistent user data directory (`%LOCALAPPDATA%\Jarvis` on Windows).
pub fn data_dir() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join("AppData").join("Local")))
            .unwrap_or_else(|| PathBuf::from("."))
    } else if cfg!(target_os = "macos") {
        dirs::home_dir()
            .map(|h| h.join("Library").join("Application Support"))
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".local").join("share")))
            .unwrap_or_else(|| PathBuf::from("."))
    };
    let dir = base.join("Jarvis");
    let _ = fs::create_dir_all(dir.join("config"));
    let _ = fs::create_dir_all(dir.join("memory"));
    dir
}

pub fn config_dir() -> PathBuf {
    data_dir().join("config")
}

pub fn api_keys_path() -> PathBuf {
    config_dir().join("api_keys.json")
}

pub fn memory_path() -> PathBuf {
    data_dir().join("memory").join("long_term.json")
}

pub fn certs_dir() -> PathBuf {
    config_dir().join("certs")
}

pub fn log_path() -> PathBuf {
    data_dir().join("jarvis.log")
}

pub fn uploads_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    for cand in [
        home.join("Downloads").join("JARVIS Uploads"),
        home.join("Documents").join("JARVIS Uploads"),
        data_dir().join("uploads"),
    ] {
        if fs::create_dir_all(&cand).is_ok() {
            return cand;
        }
    }
    data_dir().join("uploads")
}

pub fn reminders_dir() -> PathBuf {
    let dir = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".jarvis")
        .join("reminders");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn desktop_dir() -> PathBuf {
    if cfg!(target_os = "linux") {
        if let Ok(xdg) = std::env::var("XDG_DESKTOP_DIR") {
            let p = PathBuf::from(xdg);
            if p.exists() {
                return p;
            }
        }
    }
    dirs::desktop_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Desktop")))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// If `Jarvis.exe` is dropped into an older folder holding `config/api_keys.json` or
/// `memory/long_term.json`, copy them into `data_dir()` without overwriting existing files.
pub fn migrate_old_data() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(old_root) = exe.parent() else {
        return;
    };
    let dd = data_dir();
    for rel in ["config/api_keys.json", "memory/long_term.json"] {
        let src = old_root.join(rel);
        let dst = dd.join(rel);
        if src.is_file() && !dst.exists() {
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::copy(&src, &dst);
        }
    }
}

/// Find a real Python interpreter on PATH (skipping Windows Store stubs).
pub fn find_python() -> Option<String> {
    for name in ["python", "python3", "py"] {
        let mut cmd = Command::new(name);
        configure_hidden(&mut cmd);
        if let Ok(out) = cmd.arg("--version").output() {
            if out.status.success() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Ensure a path stays within the user's home directory.
pub fn is_within_home(path: &Path) -> bool {
    let Some(home) = dirs::home_dir() else {
        return false;
    };
    let home_norm = fs::canonicalize(&home).unwrap_or(home);
    let target_norm = fs::canonicalize(path).unwrap_or_else(|_| {
        // If file doesn't exist yet, canonicalize deepest existing ancestor.
        let mut cur = path.to_path_buf();
        let mut tail = Vec::new();
        while !cur.exists() {
            if let Some(name) = cur.file_name() {
                tail.push(name.to_os_string());
            } else {
                break;
            }
            if !cur.pop() {
                break;
            }
        }
        let mut base = fs::canonicalize(&cur).unwrap_or(cur);
        for seg in tail.into_iter().rev() {
            base.push(seg);
        }
        base
    });
    target_norm.starts_with(&home_norm)
}
