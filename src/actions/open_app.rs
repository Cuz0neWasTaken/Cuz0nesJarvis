//! 1:1 port of `actions/open_app.py` with all 49 app aliases & Windows launcher fallbacks.

use std::process::Command;
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::actions::win_input;
use crate::core::paths::configure_hidden;
use crate::ui::UiBridge;

const APP_ALIASES: &[(&str, &str)] = &[
    ("chrome", "chrome"),
    ("google chrome", "chrome"),
    ("firefox", "firefox"),
    ("edge", "msedge"),
    ("brave", "brave"),
    ("safari", "msedge"),
    ("opera", "opera"),
    ("whatsapp", "WhatsApp"),
    ("telegram", "Telegram"),
    ("discord", "Discord"),
    ("slack", "Slack"),
    ("zoom", "Zoom"),
    ("teams", "msteams"),
    ("skype", "skype"),
    ("signal", "signal"),
    ("spotify", "Spotify"),
    ("vlc", "vlc"),
    ("netflix", "Netflix"),
    ("vscode", "code"),
    ("visual studio code", "code"),
    ("code", "code"),
    ("terminal", "wt"),
    ("cmd", "cmd.exe"),
    ("powershell", "powershell.exe"),
    ("postman", "Postman"),
    ("git", "git-bash"),
    ("figma", "Figma"),
    ("blender", "blender"),
    ("word", "winword"),
    ("excel", "excel"),
    ("powerpoint", "powerpnt"),
    ("libreoffice", "soffice"),
    ("notepad", "notepad.exe"),
    ("textedit", "notepad.exe"),
    ("explorer", "explorer.exe"),
    ("file explorer", "explorer.exe"),
    ("finder", "explorer.exe"),
    ("task manager", "taskmgr.exe"),
    ("settings", "ms-settings:"),
    ("calculator", "calc.exe"),
    ("paint", "mspaint.exe"),
    ("instagram", "Instagram"),
    ("tiktok", "TikTok"),
    ("notion", "Notion"),
    ("obsidian", "Obsidian"),
    ("capcut", "CapCut"),
    ("steam", "steam"),
    ("epic", "EpicGamesLauncher"),
    ("epic games", "EpicGamesLauncher"),
];

pub(crate) fn match_alias(raw: &str) -> Option<&'static str> {
    let key = raw.trim().to_lowercase();
    if key.is_empty() {
        return None;
    }
    for &(alias, win_name) in APP_ALIASES {
        if alias == key {
            return Some(win_name);
        }
    }
    // Whole-word match only when query is at least 3 chars so `"c"`/`"wordpad"`/`"github desktop"`
    // cannot accidentally trigger `"chrome"` / `"winword"` / `"git-bash"`.
    if key.chars().count() >= 3 {
        let words: Vec<&str> = key
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        for &(alias, win_name) in APP_ALIASES {
            if !alias.contains(' ') && words.contains(&alias) {
                return Some(win_name);
            }
            if alias.contains(' ') && key == alias {
                return Some(win_name);
            }
        }
    }
    None
}

fn normalize(raw: &str) -> String {
    match_alias(raw)
        .map(String::from)
        .unwrap_or_else(|| raw.trim().to_string())
}

fn find_in_path(exe: &str) -> bool {
    let mut cmd = Command::new("where.exe");
    configure_hidden(&mut cmd);
    cmd.arg(exe)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn try_launch_windows(target: &str) -> bool {
    let base = target.split('.').next().unwrap_or(target);
    if find_in_path(target) || find_in_path(base) {
        // Launch directly via open::that_detached (ShellExecuteW) or Command::new without `cmd /C start`
        // so shell metacharacters in app names cannot inject commands.
        if open::that_detached(target).is_ok() || Command::new(target).spawn().is_ok() {
            thread::sleep(Duration::from_millis(600));
            return true;
        }
    }
    if target.contains(':') {
        if open::that(target).is_ok() {
            thread::sleep(Duration::from_millis(500));
            return true;
        }
    }
    // Start menu fallback
    win_input::press_key("win");
    thread::sleep(Duration::from_millis(650));
    win_input::paste_text(target);
    thread::sleep(Duration::from_millis(750));
    win_input::press_key("enter");
    thread::sleep(Duration::from_millis(1200));
    true
}

pub fn run(params: &Value, ui: &UiBridge) -> String {
    let app_name = params
        .get("app_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if app_name.is_empty() {
        return "No application name provided.".to_string();
    }
    ui.write_log(&format!("[open_app] {app_name}"));
    let normalized = normalize(&app_name);
    let mut ok = try_launch_windows(&normalized);
    if !ok && normalized.to_lowercase() != app_name.to_lowercase() {
        ok = try_launch_windows(&app_name);
    }
    if ok {
        format!("Opened {app_name}.")
    } else {
        format!("Could not confirm that {app_name} launched. It may still be loading, or it might not be installed.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_matching_avoids_false_substrings() {
        assert_eq!(match_alias("wordpad"), None);
        assert_eq!(match_alias("github desktop"), None);
        assert_eq!(match_alias("c"), None);
        assert_eq!(match_alias("chrome"), Some("chrome"));
        assert_eq!(match_alias("google chrome"), Some("chrome"));
        assert_eq!(match_alias("open notepad"), Some("notepad.exe"));
    }
}
