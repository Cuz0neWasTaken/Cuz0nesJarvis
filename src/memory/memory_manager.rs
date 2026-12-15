//! 1:1 compatible long-term & session memory manager (`memory/long_term.json`).

use std::fs;
use chrono::Local;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};

use crate::core::paths;

static LOCK: Mutex<()> = Mutex::new(());
const MAX_VALUE_LENGTH: usize = 380;
const MEMORY_MAX_CHARS: usize = 2200;
const SESSION_MAX: usize = 3;
const CATEGORIES: [&str; 6] = [
    "identity",
    "preferences",
    "projects",
    "relationships",
    "wishes",
    "notes",
];

fn empty_memory() -> Map<String, Value> {
    let mut m = Map::new();
    for cat in CATEGORIES {
        m.insert(cat.to_string(), Value::Object(Map::new()));
    }
    m
}

pub fn load_memory() -> Map<String, Value> {
    let _g = LOCK.lock();
    load_memory_unlocked()
}

fn load_memory_unlocked() -> Map<String, Value> {
    let p = paths::memory_path();
    if !p.exists() {
        return empty_memory();
    }
    let parsed = fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned());
    match parsed {
        Some(mut data) => {
            for cat in CATEGORIES {
                if !data.contains_key(cat) {
                    data.insert(cat.to_string(), Value::Object(Map::new()));
                }
            }
            data
        }
        None => empty_memory(),
    }
}

fn personal_memory_len(m: &Map<String, Value>) -> usize {
    let mut sub = Map::new();
    for cat in CATEGORIES {
        if let Some(v) = m.get(cat) {
            sub.insert(cat.to_string(), v.clone());
        }
    }
    serde_json::to_string(&Value::Object(sub))
        .map(|s| s.chars().count())
        .unwrap_or(0)
}

pub(crate) fn trim_to_limit(memory: &mut Map<String, Value>) {
    if personal_memory_len(memory) <= MEMORY_MAX_CHARS {
        return;
    }

    // Evict oldest non-identity entries first; NEVER evict `identity`.
    let mut entries: Vec<(String, String, String)> = Vec::new();
    for cat in ["notes", "wishes", "projects", "preferences", "relationships"] {
        if let Some(obj) = memory.get(cat).and_then(|v| v.as_object()) {
            for (k, v) in obj {
                if v.get("value").is_some() {
                    let upd = v
                        .get("updated")
                        .and_then(|u| u.as_str())
                        .unwrap_or("0000-00-00")
                        .to_string();
                    entries.push((cat.to_string(), k.clone(), upd));
                }
            }
        }
    }
    entries.sort_by(|a, b| a.2.cmp(&b.2));

    for (cat, key, _) in entries {
        if personal_memory_len(memory) <= MEMORY_MAX_CHARS {
            break;
        }
        if let Some(obj) = memory.get_mut(&cat).and_then(|v| v.as_object_mut()) {
            obj.remove(&key);
        }
    }
}

pub fn save_memory(mut memory: Map<String, Value>) {
    trim_to_limit(&mut memory);
    let _g = LOCK.lock();
    save_memory_unlocked(&memory);
}

fn save_memory_unlocked(memory: &Map<String, Value>) {
    let p = paths::memory_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&Value::Object(memory.clone())) {
        let _ = fs::write(p, text);
    }
}

fn truncate_value(val: &str) -> String {
    if val.chars().count() > MAX_VALUE_LENGTH {
        let prefix: String = val.chars().take(MAX_VALUE_LENGTH).collect();
        format!("{}…", prefix.trim_end())
    } else {
        val.to_string()
    }
}

pub fn update_memory(category: &str, key: &str, value: &str) -> Map<String, Value> {
    let cat = if CATEGORIES.contains(&category) {
        category
    } else {
        "notes"
    };
    let key = key.trim();
    let val = value.trim();
    if key.is_empty() || val.is_empty() {
        return load_memory();
    }

    let _g = LOCK.lock();
    let mut mem = load_memory_unlocked();
    let new_val = truncate_value(val);
    let today = Local::now().format("%Y-%m-%d").to_string();

    let obj = mem
        .entry(cat.to_string())
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut();
    if let Some(map) = obj {
        let same = map
            .get(key)
            .and_then(|e| e.get("value"))
            .and_then(|v| v.as_str())
            == Some(new_val.as_str());
        if !same {
            map.insert(
                key.to_string(),
                json!({ "value": new_val, "updated": today }),
            );
            trim_to_limit(&mut mem);
            save_memory_unlocked(&mem);
        }
    }
    mem
}

pub fn remember(key: &str, value: &str, category: &str) -> String {
    let cat = if CATEGORIES.contains(&category) {
        category
    } else {
        "notes"
    };
    update_memory(cat, key, value);
    format!("Remembered: {cat}/{key} = {value}")
}

pub fn forget(key: &str, category: &str) -> String {
    let _g = LOCK.lock();
    let mut mem = load_memory_unlocked();
    if let Some(map) = mem.get_mut(category).and_then(|v| v.as_object_mut()) {
        if map.remove(key).is_some() {
            save_memory_unlocked(&mem);
            return format!("Forgotten: {category}/{key}");
        }
    }
    format!("Not found: {category}/{key}")
}

pub fn get_identity_value(field: &str) -> String {
    let mem = load_memory();
    mem.get("identity")
        .and_then(|v| v.get(field))
        .and_then(|e| e.get("value").or(Some(e)))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn title_case(s: &str) -> String {
    s.replace('_', " ")
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_str(v: &Value) -> Option<&str> {
    v.get("value")
        .and_then(|x| x.as_str())
        .or_else(|| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
}

pub fn format_memory_for_prompt(memory: &Map<String, Value>) -> String {
    let mut lines: Vec<String> = Vec::new();

    if let Some(id) = memory.get("identity").and_then(|v| v.as_object()) {
        let ordered = [
            "name",
            "age",
            "birthday",
            "city",
            "job",
            "language",
            "school",
            "nationality",
        ];
        for f in ordered {
            if let Some(val) = id.get(f).and_then(extract_str) {
                lines.push(format!("{}: {val}", title_case(f)));
            }
        }
        for (k, v) in id {
            if ordered.contains(&k.as_str()) {
                continue;
            }
            if let Some(val) = extract_str(v) {
                lines.push(format!("{}: {val}", title_case(k)));
            }
        }
    }

    let sections: [(&str, &str, usize, bool); 5] = [
        ("preferences", "Preferences:", 15, true),
        ("projects", "Active Projects / Goals:", 8, true),
        ("relationships", "People in their life:", 10, true),
        ("wishes", "Wishes / Plans / Wants:", 8, true),
        ("notes", "Other notes:", 8, false),
    ];

    for (cat, header, limit, do_title) in sections {
        if let Some(obj) = memory.get(cat).and_then(|v| v.as_object()) {
            let mut section_lines = Vec::new();
            for (k, v) in obj.iter().take(limit) {
                if let Some(val) = extract_str(v) {
                    let label = if do_title {
                        title_case(k)
                    } else {
                        k.clone()
                    };
                    section_lines.push(format!("  - {label}: {val}"));
                }
            }
            if !section_lines.is_empty() {
                lines.push(String::new());
                lines.push(header.to_string());
                lines.extend(section_lines);
            }
        }
    }

    if lines.is_empty() {
        return String::new();
    }

    let mut result = format!(
        "[WHAT YOU KNOW ABOUT THIS PERSON — use naturally, never recite like a list]\n{}",
        lines.join("\n")
    );
    if result.chars().count() > 2000 {
        let cut: String = result.chars().take(1997).collect();
        result = format!("{cut}…");
    }
    result.push('\n');
    result
}

pub fn save_session_summary(summary: &str, language: &str) {
    let summary = summary.trim();
    if summary.is_empty() {
        return;
    }
    let _g = LOCK.lock();
    let mut mem = load_memory_unlocked();
    let mut sessions = mem
        .get("sessions")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let clipped: String = summary.chars().take(280).collect();
    let mut entry = Map::new();
    entry.insert(
        "date".into(),
        Value::String(Local::now().format("%Y-%m-%d").to_string()),
    );
    entry.insert("summary".into(), Value::String(clipped));
    if !language.trim().is_empty() {
        entry.insert("language".into(), Value::String(language.trim().into()));
    }
    sessions.push(Value::Object(entry));
    if sessions.len() > SESSION_MAX {
        let drop_n = sessions.len() - SESSION_MAX;
        sessions.drain(0..drop_n);
    }
    mem.insert("sessions".into(), Value::Array(sessions));
    save_memory_unlocked(&mem);
}

#[derive(Debug, Clone)]
pub struct SessionEntry {
    pub date: String,
    pub summary: String,
    pub language: String,
}

pub fn pop_last_session() -> Option<SessionEntry> {
    let _g = LOCK.lock();
    let mut mem = load_memory_unlocked();
    let sessions = mem.get_mut("sessions")?.as_array_mut()?;
    let last = sessions.pop()?;
    let entry = SessionEntry {
        date: last
            .get("date")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        summary: last
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        language: last
            .get("language")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    };
    save_memory_unlocked(&mem);
    Some(entry)
}

/// Mutate the `"monitors"` dictionary inside `long_term.json` under the memory lock.
pub fn with_monitors_mut<R>(f: impl FnOnce(&mut Map<String, Value>) -> R) -> R {
    let _g = LOCK.lock();
    let mut mem = load_memory_unlocked();
    let monitors = mem
        .entry("monitors".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !monitors.is_object() {
        *monitors = Value::Object(Map::new());
    }
    let res = f(monitors.as_object_mut().unwrap());
    save_memory_unlocked(&mem);
    res
}

pub fn get_monitors_snapshot() -> Map<String, Value> {
    let _g = LOCK.lock();
    load_memory_unlocked()
        .get("monitors")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_preserves_identity_and_ignores_sessions_size() {
        let mut mem = empty_memory();
        mem.get_mut("identity")
            .and_then(|v| v.as_object_mut())
            .unwrap()
            .insert("name".into(), json!({ "value": "Luqman", "updated": "2026-01-01" }));
        mem.get_mut("identity")
            .and_then(|v| v.as_object_mut())
            .unwrap()
            .insert("language".into(), json!({ "value": "English", "updated": "2026-01-01" }));

        let big_summary = "x".repeat(3500);
        mem.insert("sessions".into(), json!([{ "summary": big_summary }]));

        let notes = mem.get_mut("notes").and_then(|v| v.as_object_mut()).unwrap();
        for i in 0..40 {
            notes.insert(
                format!("n{i}"),
                json!({ "value": "y".repeat(100), "updated": format!("2026-01-{:02}", (i % 28) + 1) }),
            );
        }

        trim_to_limit(&mut mem);
        let id = mem.get("identity").and_then(|v| v.as_object()).unwrap();
        assert_eq!(id.get("name").and_then(|e| e.get("value")).and_then(|v| v.as_str()), Some("Luqman"));
        assert_eq!(id.get("language").and_then(|e| e.get("value")).and_then(|v| v.as_str()), Some("English"));
    }
}
