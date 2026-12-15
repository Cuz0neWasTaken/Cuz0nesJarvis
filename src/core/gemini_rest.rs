//! Shared Gemini REST API client (`gemini-2.5-flash` & `gemini-2.5-flash-lite`)
//! for text, grounded Google Search, and multimodal image/audio requests.

use std::time::Duration;
use base64::Engine;
use serde_json::{json, Value};

use crate::memory::config_manager;

pub const MODEL_FLASH: &str = "gemini-2.5-flash";
pub const MODEL_FLASH_LITE: &str = "gemini-2.5-flash-lite";

fn client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()?)
}

fn require_key() -> anyhow::Result<String> {
    config_manager::get_gemini_key()
        .ok_or_else(|| anyhow::anyhow!("Gemini API key not configured"))
}

fn extract_text(body: &Value) -> anyhow::Result<String> {
    if let Some(err) = body.get("error") {
        let msg = err
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("Gemini API error");
        anyhow::bail!("{msg}");
    }
    let mut out = String::new();
    if let Some(parts) = body
        .get("candidates")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(|p| p.as_array())
    {
        for p in parts {
            if let Some(t) = p.get("text").and_then(|x| x.as_str()) {
                out.push_str(t);
            }
        }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        anyhow::bail!("Empty response from Gemini");
    }
    Ok(trimmed)
}

pub fn strip_code_fences(raw: &str) -> String {
    let s = raw.trim();
    if !s.starts_with("```") {
        return s.to_string();
    }
    let mut lines: Vec<&str> = s.lines().collect();
    if !lines.is_empty() && lines[0].trim_start().starts_with("```") {
        lines.remove(0);
    }
    if !lines.is_empty() && lines.last().unwrap().trim() == "```" {
        lines.pop();
    }
    lines.join("\n").trim().to_string()
}

pub async fn generate_text(
    model: &str,
    prompt: &str,
    system_instruction: Option<&str>,
) -> anyhow::Result<String> {
    let key = require_key()?;
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={key}"
    );
    let mut payload = json!({
        "contents": [{ "parts": [{ "text": prompt }] }]
    });
    if let Some(sys) = system_instruction {
        payload["systemInstruction"] = json!({ "parts": [{ "text": sys }] });
    }
    let resp = client()?.post(&url).json(&payload).send().await?;
    let body: Value = resp.json().await?;
    extract_text(&body)
}

pub async fn generate_grounded_search(prompt: &str) -> anyhow::Result<String> {
    let key = require_key()?;
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{MODEL_FLASH}:generateContent?key={key}"
    );
    let payload = json!({
        "contents": [{ "parts": [{ "text": prompt }] }],
        "tools": [{ "google_search": {} }]
    });
    let resp = client()?.post(&url).json(&payload).send().await?;
    let body: Value = resp.json().await?;
    extract_text(&body)
}

pub async fn generate_multimodal(
    model: &str,
    prompt: &str,
    mime_type: &str,
    bytes: &[u8],
) -> anyhow::Result<String> {
    let key = require_key()?;
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={key}"
    );
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    let payload = json!({
        "contents": [{
            "parts": [
                { "inlineData": { "mimeType": mime_type, "data": b64 } },
                { "text": prompt }
            ]
        }]
    });
    let resp = client()?.post(&url).json(&payload).send().await?;
    let body: Value = resp.json().await?;
    extract_text(&body)
}
