//! 1:1 port of `actions/computer_control.py` (all 20 direct mouse/keyboard/vision/data actions).

use std::path::PathBuf;
use std::time::Duration;

use rand::seq::SliceRandom;
use rand::Rng;
use regex::Regex;
use serde_json::Value;

use crate::actions::screen_processor::capture_screen_png_with_size;
use crate::actions::win_input;
use crate::core::gemini_rest::{self, MODEL_FLASH_LITE};
use crate::core::paths::{desktop_dir, is_within_home};
use crate::memory::memory_manager;
use crate::ui::UiBridge;

fn safe_screenshot_path(raw: Option<&str>) -> PathBuf {
    if let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(s);
        if is_within_home(&p) {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            return p;
        }
    }
    let p = desktop_dir().join("jarvis_screenshot.png");
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    p
}

fn generate_random_data(data_type: &str) -> String {
    let firsts = [
        "Alex", "Jordan", "Taylor", "Morgan", "Casey", "Riley", "Jamie", "Quinn", "Avery",
        "Parker", "Sage", "Drew", "Skyler", "Logan", "Cameron",
    ];
    let lasts = [
        "Smith", "Johnson", "Williams", "Brown", "Jones", "Garcia", "Miller", "Davis",
        "Wilson", "Taylor", "Anderson", "Thomas", "Moore", "Martin",
    ];
    let domains = ["gmail.com", "outlook.com", "yahoo.com", "proton.me", "icloud.com"];
    let streets = ["Oak St", "Maple Ave", "Pine Rd", "Cedar Ln", "Elm Blvd"];
    let cities = ["New York", "Austin", "Seattle", "Chicago", "Denver"];

    let mut rng = rand::thread_rng();
    let f = *firsts.choose(&mut rng).unwrap();
    let l = *lasts.choose(&mut rng).unwrap();

    match data_type.trim().to_lowercase().as_str() {
        "first_name" => f.to_string(),
        "last_name" => l.to_string(),
        "name" => format!("{f} {l}"),
        "email" => format!(
            "{}.{}{}@{}",
            f.to_lowercase(),
            l.to_lowercase(),
            rng.gen_range(10..1000),
            domains.choose(&mut rng).unwrap()
        ),
        "username" => format!("{}{}", f.to_lowercase(), rng.gen_range(100..10000)),
        "password" => {
            let mut chars: Vec<char> = vec![
                (b'A' + rng.gen_range(0..26)) as char,
                (b'0' + rng.gen_range(0..10)) as char,
                *['!', '@', '#', '$', '%'].choose(&mut rng).unwrap(),
            ];
            let pool: Vec<char> =
                "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!@#$%"
                    .chars()
                    .collect();
            for _ in 0..9 {
                chars.push(*pool.choose(&mut rng).unwrap());
            }
            chars.shuffle(&mut rng);
            chars.into_iter().collect()
        }
        "phone" => format!(
            "+1{}{}",
            rng.gen_range(200..1000),
            rng.gen_range(1000000..10000000)
        ),
        "birthday" => format!(
            "{:02}/{:02}/{}",
            rng.gen_range(1..=12),
            rng.gen_range(1..=28),
            rng.gen_range(1980..=2000)
        ),
        "address" => format!(
            "{} {}",
            rng.gen_range(100..10000),
            streets.choose(&mut rng).unwrap()
        ),
        "zip_code" => format!("{}", rng.gen_range(10000..100000)),
        "city" => cities.choose(&mut rng).unwrap().to_string(),
        other => format!("random_{other}_{}", rng.gen_range(1000..10000)),
    }
}

async fn screen_find_coords(desc: &str) -> anyhow::Result<Option<(i32, i32)>> {
    let (png, w, h) = tokio::task::spawn_blocking(capture_screen_png_with_size).await??;
    let prompt = format!(
        "This screenshot is {w}x{h} pixels. Locate the center pixel coordinates (x,y) of: '{desc}'. \
         Reply with ONLY 'x,y' (two integers) or 'NOT_FOUND' if not visible."
    );
    let reply = gemini_rest::generate_multimodal(MODEL_FLASH_LITE, &prompt, "image/png", &png).await?;
    let re = Regex::new(r"(\d+)\s*,\s*(\d+)").unwrap();
    if let Some(c) = re.captures(&reply) {
        let x: i32 = c[1].parse()?;
        let y: i32 = c[2].parse()?;
        return Ok(Some((x, y)));
    }
    Ok(None)
}

pub async fn run(params: &Value, ui: &UiBridge) -> String {
    let action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if action.is_empty() {
        return "No action specified for computer_control.".to_string();
    }
    ui.write_log(&format!("[Computer] {action}"));

    let s = |k: &str| -> String {
        params
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let i_opt = |k: &str| -> Option<i32> { params.get(k).and_then(|v| v.as_i64()).map(|n| n as i32) };

    match action.as_str() {
        "type" => {
            let txt = s("text");
            tokio::time::sleep(Duration::from_millis(250)).await;
            let txt_clone = txt.clone();
            let _ = tokio::task::spawn_blocking(move || win_input::type_unicode(&txt_clone, 25)).await;
            let prev: String = txt.chars().take(60).collect();
            format!("Typed: {prev}{}", if txt.chars().count() > 60 { "…" } else { "" })
        }
        "smart_type" => {
            let txt = s("text");
            let clear = params
                .get("clear_first")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if clear {
                win_input::hotkey(&["ctrl", "a"]);
                tokio::time::sleep(Duration::from_millis(80)).await;
                win_input::press_key("delete");
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
            if txt.chars().count() > 20 {
                let tc = txt.clone();
                let _ = tokio::task::spawn_blocking(move || win_input::paste_text(&tc)).await;
                let prev: String = txt.chars().take(60).collect();
                format!("Smart-typed (clipboard): {prev}{}", if txt.chars().count() > 60 { "…" } else { "" })
            } else {
                let tc = txt.clone();
                let _ = tokio::task::spawn_blocking(move || win_input::type_unicode(&tc, 30)).await;
                let prev: String = txt.chars().take(60).collect();
                format!("Smart-typed: {prev}")
            }
        }
        "click" | "left_click" => {
            let (x, y) = (i_opt("x"), i_opt("y"));
            win_input::mouse_click(x, y, false, false);
            match (x, y) {
                (Some(cx), Some(cy)) => format!("Clicked ({cx}, {cy}) [left]"),
                _ => "Clicked at current position [left]".to_string(),
            }
        }
        "double_click" => {
            let (x, y) = (i_opt("x"), i_opt("y"));
            win_input::mouse_click(x, y, false, true);
            match (x, y) {
                (Some(cx), Some(cy)) => format!("Double-clicked ({cx}, {cy}) [left]"),
                _ => "Clicked at current position [left]".to_string(),
            }
        }
        "right_click" => {
            let (x, y) = (i_opt("x"), i_opt("y"));
            win_input::mouse_click(x, y, true, false);
            match (x, y) {
                (Some(cx), Some(cy)) => format!("Clicked ({cx}, {cy}) [right]"),
                _ => "Clicked at current position [right]".to_string(),
            }
        }
        "move" => {
            let x = i_opt("x").unwrap_or(0);
            let y = i_opt("y").unwrap_or(0);
            win_input::mouse_move(x, y);
            format!("Mouse → ({x}, {y})")
        }
        "drag" => {
            let x1 = i_opt("x1").unwrap_or(0);
            let y1 = i_opt("y1").unwrap_or(0);
            let x2 = i_opt("x2").unwrap_or(0);
            let y2 = i_opt("y2").unwrap_or(0);
            win_input::mouse_drag(x1, y1, x2, y2);
            format!("Dragged ({x1},{y1}) → ({x2},{y2})")
        }
        "hotkey" => {
            let keys_vec: Vec<String> = if let Some(arr) = params.get("keys").and_then(|v| v.as_array()) {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                    .collect()
            } else {
                s("keys")
                    .split('+')
                    .map(|k| k.trim().to_string())
                    .filter(|k| !k.is_empty())
                    .collect()
            };
            let refs: Vec<&str> = keys_vec.iter().map(|k| k.as_str()).collect();
            win_input::hotkey(&refs);
            format!("Hotkey: {}", keys_vec.join("+"))
        }
        "press" => {
            let k = {
                let raw = s("key");
                if raw.is_empty() { "enter".into() } else { raw }
            };
            win_input::press_key(&k);
            format!("Pressed: {k}")
        }
        "scroll" => {
            let dir = {
                let d = s("direction").to_lowercase();
                if d.is_empty() { "down".into() } else { d }
            };
            let amt = i_opt("amount").unwrap_or(3).max(1);
            let delta = amt * 120;
            match dir.as_str() {
                "up" => win_input::mouse_scroll(delta, false),
                "down" => win_input::mouse_scroll(-delta, false),
                "right" => win_input::mouse_scroll(delta, true),
                "left" => win_input::mouse_scroll(-delta, true),
                _ => win_input::mouse_scroll(-delta, false),
            }
            format!("Scrolled {dir} ×{amt}")
        }
        "copy" => {
            win_input::hotkey(&["ctrl", "c"]);
            tokio::time::sleep(Duration::from_millis(180)).await;
            win_input::clipboard_get().unwrap_or_else(|_| "(clipboard unavailable)".into())
        }
        "paste" => {
            let txt = s("text");
            let tc = txt.clone();
            let _ = tokio::task::spawn_blocking(move || win_input::paste_text(&tc)).await;
            let prev: String = txt.chars().take(60).collect();
            format!("Pasted: {prev}{}", if txt.chars().count() > 60 { "…" } else { "" })
        }
        "screenshot" => {
            let dest = safe_screenshot_path(params.get("path").and_then(|v| v.as_str()));
            match tokio::task::spawn_blocking(capture_screen_png_with_size).await {
                Ok(Ok((png, _, _))) => match std::fs::write(&dest, png) {
                    Ok(()) => format!("Screenshot saved: {}", dest.display()),
                    Err(e) => format!("computer_control 'screenshot' failed: {e}"),
                },
                Ok(Err(e)) => format!("computer_control 'screenshot' failed: {e}"),
                Err(e) => format!("computer_control 'screenshot' failed: {e}"),
            }
        }
        "screen_find" => {
            let desc = s("description");
            match screen_find_coords(&desc).await {
                Ok(Some((x, y))) => format!("{x},{y}"),
                Ok(None) => "NOT_FOUND".to_string(),
                Err(e) => format!("computer_control 'screen_find' failed: {e}"),
            }
        }
        "screen_click" => {
            let desc = s("description");
            match screen_find_coords(&desc).await {
                Ok(Some((x, y))) => {
                    tokio::time::sleep(Duration::from_millis(180)).await;
                    win_input::mouse_click(Some(x), Some(y), false, false);
                    format!("Clicked '{desc}' at ({x}, {y})")
                }
                Ok(None) => format!("Element not found on screen: '{desc}'"),
                Err(e) => format!("computer_control 'screen_click' failed: {e}"),
            }
        }
        "wait" => {
            let secs = params
                .get("seconds")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0)
                .clamp(0.0, 30.0);
            tokio::time::sleep(Duration::from_secs_f64(secs)).await;
            format!("Waited {secs}s")
        }
        "clear_field" => {
            win_input::hotkey(&["ctrl", "a"]);
            tokio::time::sleep(Duration::from_millis(100)).await;
            win_input::press_key("delete");
            "Field cleared".to_string()
        }
        "focus_window" => {
            let title = s("title");
            if win_input::focus_window_by_title(&title) {
                format!("Focused window: {title}")
            } else {
                format!("Could not find a window matching '{title}'.")
            }
        }
        "random_data" => {
            let dtype = {
                let d = s("type");
                if d.is_empty() { "name".into() } else { d }
            };
            generate_random_data(&dtype)
        }
        "user_data" => {
            let field = {
                let f = s("field");
                if f.is_empty() { "name".into() } else { f }
            };
            let v = memory_manager::get_identity_value(&field);
            if v.is_empty() {
                generate_random_data(&field)
            } else {
                v
            }
        }
        _ => format!("Unknown action: '{action}'"),
    }
}
