//! 1:1 port of `actions/background_monitor.py`.

use chrono::Local;
use md5::{Digest, Md5};
use regex::Regex;
use serde_json::json;

use crate::actions::web_search;
use crate::memory::memory_manager;

const BLOCKED_CJK_OR_CYR: &[&str] = &["крипто", "仮想通貨", "暗号資産"];

pub(crate) fn is_blocked_topic(topic: &str) -> bool {
    let tl = topic.to_lowercase();
    if BLOCKED_CJK_OR_CYR.iter().any(|b| tl.contains(b)) {
        return true;
    }
    let re = Regex::new(
        r"\b(bitcoin|btc|ethereum|eth|dogecoin|solana|binance|nft|blockchain|defi|altcoin|memecoin|crypto|cryptocurrency|kripto|cripto|krypto|stock|stocks|nasdaq|nyse|forex|s&p)\b",
    )
    .unwrap();
    re.is_match(&tl)
}

pub(crate) fn slugify(topic: &str) -> String {
    let trimmed = topic.trim().to_lowercase();
    let mut cleaned = String::new();
    let mut last_us = false;
    for ch in trimmed.chars() {
        if ch.is_alphanumeric() {
            cleaned.push(ch);
            last_us = false;
        } else if !last_us && !cleaned.is_empty() {
            cleaned.push('_');
            last_us = true;
        }
    }
    let base: String = cleaned.trim_matches('_').chars().take(36).collect();
    // Add short deterministic hash suffix when topic is empty/non-ASCII or long so distinct topics never collide.
    if base.is_empty() || !trimmed.is_ascii() || trimmed.chars().count() > 36 {
        let mut h: u32 = 2166136261;
        for b in trimmed.as_bytes() {
            h ^= *b as u32;
            h = h.wrapping_mul(16777619);
        }
        if base.is_empty() {
            format!("topic_{h:08x}")
        } else {
            format!("{base}_{h:08x}")
        }
    } else {
        base
    }
}

pub fn add_monitor(topic: &str) -> String {
    let t = topic.trim();
    if t.is_empty() {
        return "Please specify a topic to monitor.".to_string();
    }
    if is_blocked_topic(t) {
        return "I don't monitor crypto or financial topics.".to_string();
    }
    let slug = slugify(t);
    let today = Local::now().format("%Y-%m-%d").to_string();
    memory_manager::with_monitors_mut(|monitors| {
        if let Some(existing) = monitors.get(&slug) {
            let label = existing
                .get("topic")
                .and_then(|v| v.as_str())
                .unwrap_or(t);
            return format!("Already monitoring: {label}");
        }
        monitors.insert(
            slug,
            json!({
                "topic": t,
                "added": today,
                "last_check": "",
                "last_hash": ""
            }),
        );
        format!("Now monitoring: {t}")
    })
}

pub fn remove_monitor(topic: &str) -> String {
    let lower = topic.trim().to_lowercase();
    let slug = slugify(&lower);
    memory_manager::with_monitors_mut(|monitors| {
        if let Some(entry) = monitors.remove(&slug) {
            let label = entry
                .get("topic")
                .and_then(|v| v.as_str())
                .unwrap_or(&lower)
                .to_string();
            return format!("Stopped monitoring: {label}");
        }
        let matched = monitors
            .iter()
            .find(|(_, v)| {
                v.get("topic")
                    .and_then(|s| s.as_str())
                    .map(|s| s.to_lowercase().contains(&lower))
                    .unwrap_or(false)
            })
            .map(|(k, _)| k.clone());
        if let Some(k) = matched {
            if let Some(entry) = monitors.remove(&k) {
                let label = entry
                    .get("topic")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&lower)
                    .to_string();
                return format!("Stopped monitoring: {label}");
            }
        }
        format!("Not found in monitored topics: {lower}")
    })
}

pub fn list_monitors() -> Vec<String> {
    memory_manager::get_monitors_snapshot()
        .into_iter()
        .map(|(k, v)| {
            v.get("topic")
                .and_then(|s| s.as_str())
                .unwrap_or(&k)
                .to_string()
        })
        .collect()
}

pub async fn check_all() -> Vec<String> {
    let today = Local::now().format("%Y-%m-%d").to_string();
    let snapshot = memory_manager::get_monitors_snapshot();
    let mut updates: Vec<(String, String, Option<String>)> = Vec::new();
    let mut alerts = Vec::new();

    for (slug, data) in snapshot {
        if data.get("last_check").and_then(|v| v.as_str()) == Some(today.as_str()) {
            continue;
        }
        let topic = data
            .get("topic")
            .and_then(|v| v.as_str())
            .unwrap_or(&slug)
            .to_string();
        let last_hash = data
            .get("last_hash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let results = web_search::ddg_news_items(&topic, 5).await;
        if let Some(top) = results.first() {
            let title = top.title.trim();
            if !title.is_empty() {
                let mut hasher = Md5::new();
                hasher.update(title.as_bytes());
                let h: String = hex::encode(hasher.finalize()).chars().take(12).collect();
                if h != last_hash {
                    let mut msg = format!("[MONITOR_ALERT] {topic}\nHeadline: {title}");
                    if !top.snippet.trim().is_empty() {
                        let sn: String = top.snippet.chars().take(150).collect();
                        msg.push('\n');
                        msg.push_str(&sn);
                    }
                    if !top.source.trim().is_empty() {
                        msg.push_str(&format!("\nSource: {}", top.source));
                    }
                    alerts.push(msg);
                    updates.push((slug, today.clone(), Some(h)));
                } else {
                    updates.push((slug, today.clone(), None));
                }
            }
        } else {
            updates.push((slug, today.clone(), None));
        }
    }

    if !updates.is_empty() {
        memory_manager::with_monitors_mut(|monitors| {
            for (slug, date, maybe_hash) in updates {
                if let Some(obj) = monitors.get_mut(&slug).and_then(|v| v.as_object_mut()) {
                    obj.insert("last_check".into(), json!(date));
                    if let Some(h) = maybe_hash {
                        obj.insert("last_hash".into(), json!(h));
                    }
                }
            }
        });
    }
    alerts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_filter_word_boundaries_and_unicode_slugs() {
        assert!(!is_blocked_topic("coin collecting"));
        assert!(!is_blocked_topic("OAuth token rotation"));
        assert!(is_blocked_topic("bitcoin price today"));
        assert_ne!(slugify("İstanbul hava"), slugify("Москва погода"));
        assert!(!slugify("日本語ニュース").is_empty());
    }
}
