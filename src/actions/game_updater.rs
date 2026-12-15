//! 1:1 port of `actions/game_updater.py` (Steam VDF/ACF parsing, 40-entry AppID map,
//! Steam Store API search, Epic Games manifests, `schtasks JARVIS_GameUpdater`, download watcher).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use crate::core::paths::configure_hidden;
use crate::ui::UiBridge;

const KNOWN_APPIDS: &[(&str, &str)] = &[
    ("pubg", "578080"),
    ("gta 5", "271590"),
    ("gta5", "271590"),
    ("grand theft auto v", "271590"),
    ("cs2", "730"),
    ("counter-strike 2", "730"),
    ("csgo", "730"),
    ("dota 2", "570"),
    ("dota2", "570"),
    ("rust", "252490"),
    ("valheim", "892970"),
    ("cyberpunk 2077", "1091500"),
    ("cyberpunk", "1091500"),
    ("elden ring", "1245620"),
    ("apex legends", "1172470"),
    ("apex", "1172470"),
    ("goose goose duck", "1568590"),
    ("among us", "945360"),
    ("rocket league", "252950"),
    ("warframe", "230410"),
    ("destiny 2", "1085660"),
    ("team fortress 2", "440"),
    ("tf2", "440"),
    ("left 4 dead 2", "550"),
    ("l4d2", "550"),
    ("paladins", "444090"),
    ("smite", "386360"),
    ("war thunder", "236390"),
    ("world of warships", "552990"),
    ("path of exile", "238960"),
    ("poe", "238960"),
    ("lost ark", "1599340"),
    ("new world", "1063730"),
    ("terraria", "105600"),
    ("stardew valley", "413150"),
    ("baldurs gate 3", "1086940"),
    ("helldivers 2", "553850"),
    ("palworld", "1623730"),
    ("lethal company", "1966720"),
    ("garry's mod", "4000"),
];

#[derive(Debug, Clone)]
struct SteamGame {
    appid: String,
    name: String,
    state_flags: u32,
}

fn find_steam_dir() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from(r"C:\Program Files (x86)\Steam"),
        PathBuf::from(r"C:\Program Files\Steam"),
        PathBuf::from(r"C:\Steam"),
        PathBuf::from(r"D:\Steam"),
        PathBuf::from(r"E:\Steam"),
        PathBuf::from(r"F:\Steam"),
    ];
    for c in candidates {
        if c.join("steam.exe").is_file() {
            return Some(c);
        }
    }
    None
}

fn steam_libraries(steam_dir: &Path) -> Vec<PathBuf> {
    let mut libs = vec![steam_dir.join("steamapps")];
    let vdf = steam_dir.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = fs::read_to_string(&vdf) {
        let re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
        for cap in re.captures_iter(&content) {
            let p = PathBuf::from(cap[1].replace("\\\\", "\\")).join("steamapps");
            if p.is_dir() && !libs.contains(&p) {
                libs.push(p);
            }
        }
    }
    libs
}

fn list_steam_games(steam_dir: &Path) -> Vec<SteamGame> {
    let mut games = Vec::new();
    let re_id = Regex::new(r#""appid"\s+"(\d+)""#).unwrap();
    let re_name = Regex::new(r#""name"\s+"([^"]+)""#).unwrap();
    let re_state = Regex::new(r#""StateFlags"\s+"(\d+)""#).unwrap();

    for lib in steam_libraries(steam_dir) {
        if let Ok(rd) = fs::read_dir(&lib) {
            for e in rd.flatten() {
                let p = e.path();
                let fname = e.file_name().to_string_lossy().to_string();
                if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                    if let Ok(txt) = fs::read_to_string(&p) {
                        let appid = re_id.captures(&txt).map(|c| c[1].to_string()).unwrap_or_default();
                        let name = re_name.captures(&txt).map(|c| c[1].to_string()).unwrap_or_default();
                        let state = re_state
                            .captures(&txt)
                            .and_then(|c| c[1].parse::<u32>().ok())
                            .unwrap_or(4);
                        if !appid.is_empty() && !name.is_empty() {
                            games.push(SteamGame {
                                appid,
                                name,
                                state_flags: state,
                            });
                        }
                    }
                }
            }
        }
    }
    games
}

/// Interpret Steam ACF `StateFlags` bitmask cleanly.
/// Common bits: 4=FullyInstalled, 2=UpdateRequired, 512=UpdatePaused, 1024=UpdateRunning.
pub(crate) fn steam_state_status(flags: u32) -> &'static str {
    if (flags & 1024) != 0 {
        "updating"
    } else if (flags & 2) != 0 || (flags & 512) != 0 {
        "update_required"
    } else if (flags & 4) != 0 {
        "up_to_date"
    } else {
        "not_ready"
    }
}

async fn search_steam_appid(query: &str, installed: &[SteamGame]) -> Option<(String, String)> {
    let ql = query.trim().to_lowercase();
    if ql.is_empty() {
        return None;
    }
    if let Some(g) = installed.iter().find(|g| g.name.eq_ignore_ascii_case(&ql)) {
        return Some((g.appid.clone(), g.name.clone()));
    }
    if ql.chars().count() >= 3 {
        if let Some(g) = installed.iter().find(|g| g.name.to_lowercase().contains(&ql)) {
            return Some((g.appid.clone(), g.name.clone()));
        }
    }
    for &(k, id) in KNOWN_APPIDS {
        if k == ql {
            return Some((id.to_string(), query.to_string()));
        }
    }
    if ql.chars().count() >= 3 {
        let q_words: Vec<&str> = ql.split_whitespace().collect();
        for &(k, id) in KNOWN_APPIDS {
            let k_words: Vec<&str> = k.split_whitespace().collect();
            if k_words.contains(&ql.as_str()) || q_words.contains(&k) || k.starts_with(&ql) {
                return Some((id.to_string(), k.to_string()));
            }
        }
    }
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
        urlencoding::encode(query)
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent("Mozilla/5.0")
        .build()
        .ok()?;
    let resp: Value = client.get(&url).send().await.ok()?.json().await.ok()?;
    let item = resp.get("items")?.get(0)?;
    let id = item.get("id")?.as_u64()?.to_string();
    let name = item.get("name")?.as_str()?.to_string();
    Some((id, name))
}

fn list_epic_games() -> Vec<(String, String)> {
    let mut games = Vec::new();
    let progdata = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let dir = progdata.join(r"Epic\EpicGamesLauncher\Data\Manifests");
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("item") {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                        let dname = v.get("DisplayName").and_then(|x| x.as_str()).unwrap_or("");
                        let aname = v.get("AppName").and_then(|x| x.as_str()).unwrap_or("");
                        if !dname.is_empty() && !aname.is_empty() {
                            games.push((aname.to_string(), dname.to_string()));
                        }
                    }
                }
            }
        }
    }
    games
}

fn spawn_shutdown_watcher(steam_dir: PathBuf, speak: Arc<dyn Fn(String) + Send + Sync>) {
    tokio::spawn(async move {
        let mut started = false;
        for _ in 0..24 {
            let active: Vec<String> = list_steam_games(&steam_dir)
                .into_iter()
                .filter(|g| steam_state_status(g.state_flags) == "updating")
                .map(|g| g.name)
                .collect();
            if !active.is_empty() {
                started = true;
                speak(format!(
                    "Download started for {}. I'll shut down when done.",
                    active.join(", ")
                ));
                break;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        if !started {
            return;
        }
        for _ in 0..(12 * 120) {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let active = list_steam_games(&steam_dir)
                .into_iter()
                .any(|g| steam_state_status(g.state_flags) == "updating");
            if !active {
                speak("Download complete. Shutting down now.".into());
                tokio::time::sleep(Duration::from_secs(5)).await;
                let mut cmd = Command::new("shutdown");
                configure_hidden(&mut cmd);
                let _ = cmd.args(["/s", "/t", "10"]).spawn();
                return;
            }
        }
        speak("Download taking too long. Cancelling auto-shutdown.".into());
    });
}

pub async fn run(params: &Value, ui: &UiBridge, speak: Arc<dyn Fn(String) + Send + Sync>) -> String {
    let action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("update")
        .trim()
        .to_lowercase();
    let platform = params
        .get("platform")
        .and_then(|v| v.as_str())
        .unwrap_or("both")
        .trim()
        .to_lowercase();
    let game_name = params
        .get("game_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let app_id = params
        .get("app_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let hour = params.get("hour").and_then(|v| v.as_i64()).unwrap_or(3).clamp(0, 23);
    let minute = params.get("minute").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 59);
    let shutdown_when_done = params
        .get("shutdown_when_done")
        .map(|v| v.as_bool().unwrap_or_else(|| v.as_str() == Some("true")))
        .unwrap_or(false);

    let output = match action.as_str() {
        "schedule" => {
            let exe = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "Jarvis.exe".into());
            let tr = format!("\"{exe}\" --scheduled-game-update");
            let st = format!("{hour:02}:{minute:02}");
            let mut cmd = Command::new("schtasks");
            configure_hidden(&mut cmd);
            let ok = cmd
                .args(["/Create", "/TN", "JARVIS_GameUpdater", "/TR", &tr, "/SC", "DAILY", "/ST", &st, "/F"])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if ok {
                format!("Daily game update scheduled at {st}.")
            } else {
                "Failed to schedule game update task.".to_string()
            }
        }
        "cancel_schedule" => {
            let mut cmd = Command::new("schtasks");
            configure_hidden(&mut cmd);
            let ok = cmd
                .args(["/Delete", "/TN", "JARVIS_GameUpdater", "/F"])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if ok {
                "Scheduled update cancelled.".to_string()
            } else {
                "No scheduled update found.".to_string()
            }
        }
        "schedule_status" => {
            let mut cmd = Command::new("schtasks");
            configure_hidden(&mut cmd);
            match cmd
                .args(["/Query", "/TN", "JARVIS_GameUpdater", "/FO", "LIST"])
                .output()
            {
                Ok(o) if o.status.success() => {
                    let s = String::from_utf8_lossy(&o.stdout);
                    let next = s
                        .lines()
                        .find(|l| l.contains("Next Run") || l.contains("Sonraki"))
                        .unwrap_or("")
                        .trim();
                    format!("Game update scheduled. {next}")
                }
                _ => "No scheduled game update found.".to_string(),
            }
        }
        "list" => {
            let mut parts = Vec::new();
            if platform == "steam" || platform == "both" {
                if let Some(sd) = find_steam_dir() {
                    let gs = list_steam_games(&sd);
                    let names: Vec<String> = gs.iter().take(8).map(|g| g.name.clone()).collect();
                    let extra = if gs.len() > 8 {
                        format!(" and {} more", gs.len() - 8)
                    } else {
                        String::new()
                    };
                    parts.push(format!("Steam ({} games): {}{extra}.", gs.len(), names.join(", ")));
                } else {
                    parts.push("Steam not found.".to_string());
                }
            }
            if platform == "epic" || platform == "both" {
                let eg = list_epic_games();
                let names: Vec<String> = eg.iter().take(8).map(|(_, n)| n.clone()).collect();
                let extra = if eg.len() > 8 {
                    format!(" and {} more", eg.len() - 8)
                } else {
                    String::new()
                };
                parts.push(format!("Epic ({} games): {}{extra}.", eg.len(), names.join(", ")));
            }
            parts.join(" | ")
        }
        "download_status" => {
            let mut parts = Vec::new();
            if platform == "steam" || platform == "both" {
                if let Some(sd) = find_steam_dir() {
                    let gs = list_steam_games(&sd);
                    let dl: Vec<String> = gs
                        .iter()
                        .filter(|g| steam_state_status(g.state_flags) == "updating")
                        .map(|g| g.name.clone())
                        .collect();
                    let pend: Vec<String> = gs
                        .iter()
                        .filter(|g| steam_state_status(g.state_flags) == "update_required")
                        .take(5)
                        .map(|g| g.name.clone())
                        .collect();
                    if !dl.is_empty() {
                        parts.push(format!("Downloading: {}.", dl.join(", ")));
                    }
                    if !pend.is_empty() {
                        parts.push(format!("Pending updates: {}.", pend.join(", ")));
                    }
                    if dl.is_empty() && pend.is_empty() {
                        parts.push("No active downloads or pending updates.".to_string());
                    }
                }
            }
            if platform == "epic" || platform == "both" {
                parts.push("Epic download status not available directly.".to_string());
            }
            parts.join(" ")
        }
        "install" | "update" => {
            let mut parts = Vec::new();
            if platform == "steam" || platform == "both" {
                if let Some(sd) = find_steam_dir() {
                    let installed = list_steam_games(&sd);
                    if let Some(ref gn) = game_name {
                        let gnl = gn.to_lowercase();
                        if let Some(found) = installed.iter().find(|g| g.name.to_lowercase().contains(&gnl)) {
                            let _ = open::that(format!("steam://update/{}", found.appid));
                            parts.push(format!("Steam: Triggered update for {}.", found.name));
                        } else if let Some(aid) = app_id.clone() {
                            let _ = open::that(format!("steam://install/{aid}"));
                            parts.push(format!("Steam: Triggered install for {gn} (AppID {aid})."));
                        } else if let Some((aid, matched_name)) = search_steam_appid(gn, &installed).await {
                            let _ = open::that(format!("steam://install/{aid}"));
                            parts.push(format!("Steam: Triggered install for {matched_name} (AppID {aid})."));
                        } else {
                            parts.push(format!("Steam: Could not find '{gn}'."));
                        }
                    } else if action == "install" {
                        parts.push("Steam: Please specify a game name to install.".to_string());
                    } else {
                        let pending: Vec<&SteamGame> = installed
                            .iter()
                            .filter(|g| steam_state_status(g.state_flags) == "update_required")
                            .collect();
                        for g in &pending {
                            let _ = open::that(format!("steam://update/{}", g.appid));
                        }
                        if pending.is_empty() {
                            parts.push("Steam: All installed games are up to date.".to_string());
                        } else {
                            parts.push(format!("Steam: Triggered updates for {} game(s).", pending.len()));
                        }
                    }
                    if shutdown_when_done {
                        spawn_shutdown_watcher(sd, speak.clone());
                    }
                } else {
                    parts.push("Steam: Not installed.".to_string());
                }
            }
            if platform == "epic" || platform == "both" {
                let eg = list_epic_games();
                if eg.is_empty() {
                    parts.push("Epic: No games found.".to_string());
                } else {
                    let mut triggered = 0usize;
                    for (aname, dname) in &eg {
                        if let Some(ref gn) = game_name {
                            if !dname.to_lowercase().contains(&gn.to_lowercase()) {
                                continue;
                            }
                        }
                        let _ = open::that(format!(
                            "com.epicgames.launcher://apps/{aname}?action=launch&silent=true"
                        ));
                        triggered += 1;
                        if triggered >= 10 {
                            break;
                        }
                    }
                    parts.push(format!("Epic: Checked/triggered {triggered} game(s)."));
                }
            }
            parts.join(" | ")
        }
        _ => format!("Unknown action: '{action}'."),
    };

    let _ = speak; // Tool response is already spoken/returned cleanly by Gemini Live.
    let short: String = output.chars().take(100).collect();
    ui.write_log(&format!("[GameUpdater] {short}"));
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_state_flags_bitmask_handled_accurately() {
        assert_eq!(steam_state_status(4), "up_to_date");
        assert_eq!(steam_state_status(6), "update_required");
        assert_eq!(steam_state_status(516), "update_required");
        assert_eq!(steam_state_status(1026), "updating");
        assert_eq!(steam_state_status(1030), "updating");
        assert_eq!(steam_state_status(0), "not_ready");
    }
}
