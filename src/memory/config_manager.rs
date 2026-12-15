//! 1:1 compatible config store for `config/api_keys.json`.

use std::fs;
use serde_json::{Map, Value};

use crate::core::paths;

pub fn load_config() -> Map<String, Value> {
    let p = paths::api_keys_path();
    if !p.exists() {
        return Map::new();
    }
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn save_config(map: &Map<String, Value>) {
    let p = paths::api_keys_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&Value::Object(map.clone())) {
        let _ = fs::write(p, text);
    }
}

pub fn update_field(key: &str, value: Value) {
    let mut cfg = load_config();
    cfg.insert(key.to_string(), value);
    save_config(&cfg);
}

pub fn get_gemini_key() -> Option<String> {
    load_config()
        .get("gemini_api_key")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn is_configured() -> bool {
    get_gemini_key().map(|k| k.len() > 15).unwrap_or(false)
}

pub fn save_api_key(key: &str) {
    update_field("gemini_api_key", Value::String(key.trim().to_string()));
}

pub fn get_assistant_name() -> String {
    load_config()
        .get("assistant_name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("JARVIS")
        .to_string()
}

pub fn get_user_name() -> String {
    load_config()
        .get("user_name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn save_assistant_config(assistant_name: &str, user_name: &str) {
    let mut cfg = load_config();
    let an = assistant_name.trim();
    cfg.insert(
        "assistant_name".into(),
        Value::String(if an.is_empty() { "JARVIS" } else { an }.into()),
    );
    cfg.insert("user_name".into(), Value::String(user_name.trim().into()));
    save_config(&cfg);
}

pub fn get_brief_enabled() -> bool {
    load_config()
        .get("morning_brief_enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

pub fn save_brief_enabled(enabled: bool) {
    update_field("morning_brief_enabled", Value::Bool(enabled));
}

pub fn check_updates_enabled() -> bool {
    load_config()
        .get("check_updates")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

pub fn get_ui_theme() -> String {
    load_config()
        .get("ui_theme")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "classic_jarvis".to_string())
}

pub fn get_christmas_theme() -> bool {
    load_config()
        .get("christmas_theme")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn save_christmas_theme(enabled: bool) {
    update_field("christmas_theme", Value::Bool(enabled));
}

pub fn get_ui_color() -> Option<String> {
    load_config()
        .get("ui_color")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| s.starts_with('#') && s.len() == 7)
}

pub fn save_ui_color(hex: &str) {
    update_field("ui_color", Value::String(hex.trim().to_lowercase()));
}

pub fn save_ui_theme(theme_id: &str, custom_hex: Option<&str>, is_custom_color: bool) {
    let mut cfg = load_config();
    cfg.insert("ui_theme".into(), Value::String(theme_id.to_string()));
    cfg.insert("ui_color_custom".into(), Value::Bool(is_custom_color));
    if let Some(hex) = custom_hex {
        cfg.insert("ui_color".into(), Value::String(hex.trim().to_lowercase()));
    }
    save_config(&cfg);
}

pub fn get_os_system() -> String {
    load_config()
        .get("os_system")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if cfg!(target_os = "windows") {
                "windows".into()
            } else if cfg!(target_os = "macos") {
                "mac".into()
            } else {
                "linux".into()
            }
        })
}

pub fn get_camera_index() -> Option<i32> {
    load_config()
        .get("camera_index")
        .and_then(|v| v.as_i64())
        .map(|n| n as i32)
}

pub fn save_camera_index(idx: i32) {
    update_field("camera_index", Value::Number(idx.into()));
}

// ── Telegram Remote Control Configuration ────────────────────────────────────

pub fn get_telegram_token() -> Option<String> {
    load_config()
        .get("telegram_bot_token")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_telegram_token(token: &str) {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        let mut cfg = load_config();
        cfg.remove("telegram_bot_token");
        cfg.remove("telegram_bot_username");
        save_config(&cfg);
    } else {
        update_field("telegram_bot_token", Value::String(trimmed.to_string()));
    }
}

pub fn get_telegram_enabled() -> bool {
    let cfg = load_config();
    cfg.get("telegram_enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| get_telegram_token().is_some())
}

pub fn save_telegram_enabled(enabled: bool) {
    update_field("telegram_enabled", Value::Bool(enabled));
}

pub fn get_telegram_allowed_chats() -> Vec<i64> {
    load_config()
        .get("telegram_allowed_chat_ids")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_i64()).collect())
        .unwrap_or_default()
}

pub fn save_telegram_allowed_chats(ids: &[i64]) {
    let arr: Vec<Value> = ids.iter().map(|&id| Value::Number(id.into())).collect();
    update_field("telegram_allowed_chat_ids", Value::Array(arr));
}

pub fn add_telegram_allowed_chat(chat_id: i64) -> Vec<i64> {
    let mut ids = get_telegram_allowed_chats();
    if !ids.contains(&chat_id) {
        ids.push(chat_id);
        save_telegram_allowed_chats(&ids);
    }
    ids
}

pub fn remove_telegram_allowed_chat(chat_id: i64) -> Vec<i64> {
    let mut ids = get_telegram_allowed_chats();
    ids.retain(|&id| id != chat_id);
    save_telegram_allowed_chats(&ids);
    ids
}

pub fn get_telegram_bot_username() -> Option<String> {
    load_config()
        .get("telegram_bot_username")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_telegram_bot_username(username: &str) {
    update_field(
        "telegram_bot_username",
        Value::String(username.trim().to_string()),
    );
}
