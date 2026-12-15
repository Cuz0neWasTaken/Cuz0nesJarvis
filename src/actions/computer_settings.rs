//! 1:1 port of `actions/computer_settings.py` (all 59 actions + parameterized actions + dangerous guard + Gemini fallback).

use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::actions::win_input;
use crate::core::gemini_rest::{self, MODEL_FLASH_LITE};
use crate::core::paths::configure_hidden;
use crate::ui::UiBridge;

fn ps_run(script: &str) -> anyhow::Result<String> {
    let mut cmd = Command::new("powershell");
    configure_hidden(&mut cmd);
    let out = cmd
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn adjust_brightness(delta: i32) {
    let script = format!(
        "$cur = (Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightness).CurrentBrightness; \
         $next = [Math]::Max(0, [Math]::Min(100, $cur + ({delta}))); \
         (Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods).WmiSetBrightness(1, $next)"
    );
    let _ = ps_run(&script);
}

fn toggle_dark_mode() {
    let script = r#"
$p = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$cur = (Get-ItemProperty -Path $p -Name AppsUseLightTheme -ErrorAction SilentlyContinue).AppsUseLightTheme
if ($null -eq $cur) { $cur = 1 }
$next = 1 - [int]$cur
Set-ItemProperty -Path $p -Name AppsUseLightTheme -Value $next -Type DWord
Set-ItemProperty -Path $p -Name SystemUsesLightTheme -Value $next -Type DWord
"#;
    let _ = ps_run(script);
}

fn toggle_wifi() {
    let script = r#"
$a = Get-NetAdapter | Where-Object {$_.PhysicalMediaType -eq 'Native 802.11'} | Select-Object -First 1
if ($a) {
    if ($a.Status -eq 'Up') { Disable-NetAdapter -Name $a.Name -Confirm:$false }
    else { Enable-NetAdapter -Name $a.Name -Confirm:$false }
}
"#;
    let _ = ps_run(script);
}

pub async fn run(params: &Value, ui: &UiBridge) -> String {
    let mut raw_action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .replace([' ', '-'], "_");
    let description = params
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let mut value_str = params
        .get("value")
        .and_then(|v| {
            v.as_str()
                .map(|s| s.to_string())
                .or_else(|| Some(v.to_string()))
        })
        .unwrap_or_default();

    if raw_action.is_empty() && !description.is_empty() {
        let prompt = format!(
            "Map this computer command to a JSON object {{\"action\": \"...\", \"value\": null}} using one of: volume_up, volume_down, volume_set, mute, unmute, toggle_mute, brightness_up, brightness_down, sleep_display, pause_video, close_app, close_window, fullscreen, minimize, maximize, snap_left, snap_right, switch_window, show_desktop, task_manager, focus_search, refresh_page, close_tab, new_tab, next_tab, prev_tab, go_back, go_forward, zoom_in, zoom_out, zoom_reset, find_on_page, scroll_up, scroll_down, scroll_top, scroll_bottom, page_up, page_down, copy, paste, cut, undo, redo, select_all, save, enter, escape, screenshot, lock_screen, open_settings, file_explorer, open_run, dark_mode, toggle_wifi, restart, shutdown, type_text, press_key.\nCommand: {description}\nReturn ONLY raw JSON."
        );
        if let Ok(txt) = gemini_rest::generate_text(MODEL_FLASH_LITE, &prompt, None).await {
            let cleaned = gemini_rest::strip_code_fences(&txt);
            if let Ok(parsed) = serde_json::from_str::<Value>(&cleaned) {
                if let Some(a) = parsed.get("action").and_then(|v| v.as_str()) {
                    raw_action = a.trim().to_lowercase().replace([' ', '-'], "_");
                }
                if value_str.is_empty() {
                    if let Some(v) = parsed.get("value").filter(|v| !v.is_null()) {
                        value_str = v
                            .as_str()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| v.to_string());
                    }
                }
            }
        }
        if raw_action.is_empty() {
            raw_action = description.to_lowercase().replace(' ', "_");
        }
    }

    if raw_action.is_empty() {
        return "No action could be determined.".to_string();
    }

    ui.write_log(&format!("[Settings] {raw_action}"));

    // Dangerous action confirmation guard
    if matches!(raw_action.as_str(), "restart" | "shutdown") {
        let confirmed_bool = params
            .get("confirmed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let conf = params
            .get("confirmed")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if !confirmed_bool && !matches!(conf.as_str(), "yes" | "true" | "1" | "confirm") {
            return format!(
                "This will {raw_action} the computer. Please confirm by calling again with confirmed=yes."
            );
        }
    }

    let action = raw_action.as_str();
    match action {
        "volume_set" => {
            let v: u8 = value_str
                .trim()
                .trim_end_matches('%')
                .trim()
                .parse::<i32>()
                .unwrap_or(50)
                .clamp(0, 100) as u8;
            match win_input::set_master_volume_pct(v) {
                Ok(()) => format!("Volume set to {v}%."),
                Err(e) => format!("Could not set volume: {e}"),
            }
        }
        "type_text" | "write_on_screen" | "type" | "write" => {
            let txt = if !value_str.trim().is_empty() {
                value_str.trim().to_string()
            } else {
                params
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            if txt.is_empty() {
                return "No text provided to type.".to_string();
            }
            win_input::paste_text(&txt);
            let press_enter = params
                .get("press_enter")
                .map(|v| {
                    v.as_bool().unwrap_or_else(|| {
                        matches!(
                            v.as_str().unwrap_or("").to_lowercase().as_str(),
                            "true" | "1" | "yes"
                        )
                    })
                })
                .unwrap_or(false);
            if press_enter {
                tokio::time::sleep(Duration::from_millis(100)).await;
                win_input::press_key("enter");
            }
            let preview: String = txt.chars().take(80).collect();
            format!("Typed: {preview}")
        }
        "press_key" => {
            let k = if !value_str.trim().is_empty() {
                value_str.trim().to_string()
            } else {
                params
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            if k.is_empty() {
                return "No key specified.".to_string();
            }
            win_input::press_key(&k);
            format!("Pressed: {k}")
        }
        "reload_n" | "refresh_n" | "reload_page_n" => {
            let n = value_str.trim().parse::<u32>().unwrap_or(1).max(1).min(20);
            for _ in 0..n {
                win_input::press_key("f5");
                tokio::time::sleep(Duration::from_millis(800)).await;
            }
            format!("Reloaded {n} time(s).")
        }
        "scroll_up" => {
            let amt = value_str.trim().parse::<i32>().unwrap_or(500);
            win_input::mouse_scroll(amt.abs(), false);
            "Scrolled up.".to_string()
        }
        "scroll_down" => {
            let amt = value_str.trim().parse::<i32>().unwrap_or(500);
            win_input::mouse_scroll(-amt.abs(), false);
            "Scrolled down.".to_string()
        }
        "volume_up" => {
            for _ in 0..5 {
                win_input::press_key("volumeup");
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            "Done: volume_up.".to_string()
        }
        "volume_down" => {
            for _ in 0..5 {
                win_input::press_key("volumedown");
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            "Done: volume_down.".to_string()
        }
        "mute" => {
            if win_input::set_master_mute(true).is_err() {
                win_input::press_key("volumemute");
            }
            "Done: mute.".to_string()
        }
        "unmute" => {
            if win_input::set_master_mute(false).is_err() {
                win_input::press_key("volumemute");
            }
            "Done: unmute.".to_string()
        }
        "toggle_mute" => {
            win_input::press_key("volumemute");
            "Done: toggle_mute.".to_string()
        }
        "brightness_up" => {
            adjust_brightness(10);
            "Done: brightness_up.".to_string()
        }
        "brightness_down" => {
            adjust_brightness(-10);
            "Done: brightness_down.".to_string()
        }
        "sleep_display" | "screen_off" => {
            win_input::sleep_display();
            format!("Done: {action}.")
        }
        "pause_video" | "play_pause" => {
            win_input::press_key("space");
            format!("Done: {action}.")
        }
        "close_app" => {
            win_input::hotkey(&["alt", "f4"]);
            "Done: close_app.".to_string()
        }
        "close_window" | "close_tab" => {
            win_input::hotkey(&["ctrl", "w"]);
            format!("Done: {action}.")
        }
        "full_screen" | "fullscreen" => {
            win_input::press_key("f11");
            format!("Done: {action}.")
        }
        "minimize" => {
            win_input::hotkey(&["win", "down"]);
            "Done: minimize.".to_string()
        }
        "maximize" => {
            win_input::hotkey(&["win", "up"]);
            "Done: maximize.".to_string()
        }
        "snap_left" => {
            win_input::hotkey(&["win", "left"]);
            "Done: snap_left.".to_string()
        }
        "snap_right" => {
            win_input::hotkey(&["win", "right"]);
            "Done: snap_right.".to_string()
        }
        "switch_window" => {
            win_input::hotkey(&["alt", "tab"]);
            "Done: switch_window.".to_string()
        }
        "show_desktop" => {
            win_input::hotkey(&["win", "d"]);
            "Done: show_desktop.".to_string()
        }
        "task_manager" => {
            win_input::hotkey(&["ctrl", "shift", "esc"]);
            "Done: task_manager.".to_string()
        }
        "focus_search" => {
            win_input::hotkey(&["ctrl", "l"]);
            "Done: focus_search.".to_string()
        }
        "refresh_page" | "reload" => {
            win_input::press_key("f5");
            format!("Done: {action}.")
        }
        "new_tab" => {
            win_input::hotkey(&["ctrl", "t"]);
            "Done: new_tab.".to_string()
        }
        "next_tab" => {
            win_input::hotkey(&["ctrl", "tab"]);
            "Done: next_tab.".to_string()
        }
        "prev_tab" => {
            win_input::hotkey(&["ctrl", "shift", "tab"]);
            "Done: prev_tab.".to_string()
        }
        "go_back" => {
            win_input::hotkey(&["alt", "left"]);
            "Done: go_back.".to_string()
        }
        "go_forward" => {
            win_input::hotkey(&["alt", "right"]);
            "Done: go_forward.".to_string()
        }
        "zoom_in" => {
            win_input::hotkey(&["ctrl", "+"]);
            "Done: zoom_in.".to_string()
        }
        "zoom_out" => {
            win_input::hotkey(&["ctrl", "-"]);
            "Done: zoom_out.".to_string()
        }
        "zoom_reset" => {
            win_input::hotkey(&["ctrl", "0"]);
            "Done: zoom_reset.".to_string()
        }
        "find_on_page" => {
            win_input::hotkey(&["ctrl", "f"]);
            "Done: find_on_page.".to_string()
        }
        "scroll_top" => {
            win_input::hotkey(&["ctrl", "home"]);
            "Done: scroll_top.".to_string()
        }
        "scroll_bottom" => {
            win_input::hotkey(&["ctrl", "end"]);
            "Done: scroll_bottom.".to_string()
        }
        "page_up" => {
            win_input::press_key("pageup");
            "Done: page_up.".to_string()
        }
        "page_down" => {
            win_input::press_key("pagedown");
            "Done: page_down.".to_string()
        }
        "copy" => {
            win_input::hotkey(&["ctrl", "c"]);
            "Done: copy.".to_string()
        }
        "paste" => {
            win_input::hotkey(&["ctrl", "v"]);
            "Done: paste.".to_string()
        }
        "cut" => {
            win_input::hotkey(&["ctrl", "x"]);
            "Done: cut.".to_string()
        }
        "undo" => {
            win_input::hotkey(&["ctrl", "z"]);
            "Done: undo.".to_string()
        }
        "redo" => {
            win_input::hotkey(&["ctrl", "y"]);
            "Done: redo.".to_string()
        }
        "select_all" => {
            win_input::hotkey(&["ctrl", "a"]);
            "Done: select_all.".to_string()
        }
        "save" => {
            win_input::hotkey(&["ctrl", "s"]);
            "Done: save.".to_string()
        }
        "enter" => {
            win_input::press_key("enter");
            "Done: enter.".to_string()
        }
        "escape" => {
            win_input::press_key("escape");
            "Done: escape.".to_string()
        }
        "screenshot" => {
            win_input::hotkey(&["win", "shift", "s"]);
            "Done: screenshot.".to_string()
        }
        "lock_screen" => {
            let mut cmd = Command::new("rundll32.exe");
            configure_hidden(&mut cmd);
            let _ = cmd.args(["user32.dll,LockWorkStation"]).spawn();
            "Done: lock_screen.".to_string()
        }
        "open_settings" => {
            let _ = open::that("ms-settings:");
            "Done: open_settings.".to_string()
        }
        "file_explorer" => {
            win_input::hotkey(&["win", "e"]);
            "Done: file_explorer.".to_string()
        }
        "open_run" => {
            win_input::hotkey(&["win", "r"]);
            "Done: open_run.".to_string()
        }
        "dark_mode" => {
            toggle_dark_mode();
            "Done: dark_mode.".to_string()
        }
        "toggle_wifi" => {
            toggle_wifi();
            "Done: toggle_wifi.".to_string()
        }
        "restart" => {
            let mut cmd = Command::new("shutdown");
            configure_hidden(&mut cmd);
            let _ = cmd.args(["/r", "/t", "10"]).spawn();
            "Done: restart.".to_string()
        }
        "shutdown" => {
            let mut cmd = Command::new("shutdown");
            configure_hidden(&mut cmd);
            let _ = cmd.args(["/s", "/t", "10"]).spawn();
            "Done: shutdown.".to_string()
        }
        _ => format!("Unknown action: '{raw_action}'."),
    }
}
