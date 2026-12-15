//! 1:1 port of `actions/youtube_video.py` (play, summarize, get_info, trending).

use std::collections::HashSet;
use std::time::Duration;

use chrono::Local;
use regex::Regex;
use serde_json::Value;

use crate::core::gemini_rest::{self, MODEL_FLASH};
use crate::core::paths::desktop_dir;
use crate::ui::UiBridge;

const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

fn yt_client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(UA)
        .build()?)
}

fn extract_video_id(url: &str) -> Option<String> {
    let re = Regex::new(r"(?:v=|/v/|youtu\.be/|/embed/|/shorts/)([A-Za-z0-9_-]{11})").ok()?;
    re.captures(url).map(|c| c[1].to_string())
}

/// Extract a balanced JSON `[...]` array immediately after `marker` (e.g. `"\"captionTracks\":"`),
/// handling nested arrays like `"name":{"runs":[{"text":"English"}]}` and quoted `]` safely.
pub(crate) fn extract_json_array_after(haystack: &str, marker: &str) -> Option<String> {
    let idx = haystack.find(marker)?;
    let rest = &haystack[idx + marker.len()..];
    let start = rest.find('[')?;
    let bytes = rest.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for (rel_i, &b) in bytes[start..].iter().enumerate() {
        if esc {
            esc = false;
            continue;
        }
        if in_str {
            if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'[' => depth += 1,
            b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(rest[start..=start + rel_i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

async fn fetch_captions_text(vid: &str) -> anyhow::Result<String> {
    let client = yt_client()?;
    let watch_url = format!("https://www.youtube.com/watch?v={vid}");
    let html = client
        .get(&watch_url)
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await?
        .text()
        .await?;

    let tracks_raw = extract_json_array_after(&html, "\"captionTracks\":")
        .ok_or_else(|| anyhow::anyhow!("No captions found for this video"))?;
    let tracks: Value = serde_json::from_str(&tracks_raw)?;
    let arr = tracks
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Invalid captionTracks"))?;

    let langs = ["en", "tr", "de", "fr", "es", "it", "pt", "ru", "ja", "ko", "ar", "zh"];
    let mut chosen_url: Option<String> = None;
    for l in langs {
        if let Some(t) = arr
            .iter()
            .find(|x| x.get("languageCode").and_then(|v| v.as_str()) == Some(l))
        {
            if let Some(u) = t.get("baseUrl").and_then(|v| v.as_str()) {
                chosen_url = Some(u.to_string());
                break;
            }
        }
    }
    if chosen_url.is_none() {
        chosen_url = arr
            .first()
            .and_then(|t| t.get("baseUrl"))
            .and_then(|v| v.as_str())
            .map(String::from);
    }
    let cap_url = chosen_url.ok_or_else(|| anyhow::anyhow!("No caption URL available"))?;
    let xml = client.get(&cap_url).send().await?.text().await?;

    let re_text = Regex::new(r"(?s)<text[^>]*>(.*?)</text>")?;
    let mut words = Vec::new();
    for m in re_text.captures_iter(&xml) {
        let cleaned = crate::actions::web_search::decode_html_entities(&m[1]).replace('\n', " ");
        let t = cleaned.trim();
        if !t.is_empty() {
            words.push(t.to_string());
        }
    }
    if words.is_empty() {
        anyhow::bail!("Transcript was empty");
    }
    Ok(words.join(" "))
}

pub async fn run(params: &Value, ui: &UiBridge) -> String {
    let action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("play")
        .trim()
        .to_lowercase();
    ui.write_log(&format!("[YouTube] Action: {action}"));

    match action.as_str() {
        "play" => {
            let query = params
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if query.is_empty() {
                return "Please tell me what you'd like to watch, sir.".to_string();
            }
            ui.write_log(&format!("[YouTube] Searching: {query}"));
            let search_url = format!(
                "https://www.youtube.com/results?search_query={}&sp=EgIQAQ%3D%3D",
                urlencoding::encode(query).replace("%20", "+")
            );
            if let Ok(client) = yt_client() {
                if let Ok(resp) = client
                    .get(&search_url)
                    .header("Accept-Language", "en-US,en;q=0.9")
                    .send()
                    .await
                {
                    if let Ok(html) = resp.text().await {
                        let re = Regex::new(r#""videoId":"([A-Za-z0-9_-]{11})""#).unwrap();
                        let mut seen = HashSet::new();
                        for cap in re.captures_iter(&html) {
                            let vid = &cap[1];
                            if seen.insert(vid.to_string())
                                && !html.contains(&format!("/shorts/{vid}"))
                            {
                                let _ = open::that(format!("https://www.youtube.com/watch?v={vid}"));
                                return format!("Playing: {query}");
                            }
                        }
                    }
                }
            }
            let _ = open::that(&search_url);
            format!("Opened YouTube search for: {query} (manual selection required)")
        }
        "summarize" => {
            let url = params
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let Some(vid) = extract_video_id(url) else {
                return "Please provide a valid YouTube video URL to summarize, sir.".to_string();
            };
            let transcript = match fetch_captions_text(&vid).await {
                Ok(t) => t,
                Err(e) => return format!("Could not retrieve YouTube transcript: {e}"),
            };
            let truncated: String = transcript.chars().take(80_000).collect();
            let sys = "You are JARVIS. Summarize the YouTube video transcript in a 1-sentence overview followed by 3-5 key points. Address the user as 'sir' and match the transcript's language.";
            let summary = match gemini_rest::generate_text(
                MODEL_FLASH,
                &format!("Please summarize this YouTube video transcript:\n\n{truncated}"),
                Some(sys),
            )
            .await
            {
                Ok(s) => s,
                Err(e) => return format!("Summary generation failed: {e}"),
            };
            ui.show_content("YOUTUBE SUMMARY", &summary);
            if params.get("save").and_then(|v| v.as_bool()).unwrap_or(false) {
                let ts = Local::now().format("%Y%m%d_%H%M%S");
                let out_path = desktop_dir().join(format!("youtube_summary_{ts}.txt"));
                let body = format!(
                    "JARVIS — YouTube Summary\n{}\nURL: {url}\nDate: {}\n\n{summary}",
                    "─".repeat(50),
                    Local::now().format("%Y-%m-%d %H:%M")
                );
                let _ = std::fs::write(&out_path, body);
                let _ = open::that(&out_path);
                return format!("Summary complete and saved to Desktop: {}", out_path.display());
            }
            summary
        }
        "get_info" => {
            let url = params
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let Some(vid) = extract_video_id(url) else {
                return "Please provide a valid YouTube video URL, sir.".to_string();
            };
            let Ok(client) = yt_client() else {
                return "HTTP client error.".to_string();
            };
            let Ok(html) = client
                .get(format!("https://www.youtube.com/watch?v={vid}"))
                .header("Accept-Language", "en-US,en;q=0.9")
                .send()
                .await
                .and_then(|r| Ok(r))
            else {
                return "Failed to fetch video info.".to_string();
            };
            let Ok(body) = html.text().await else {
                return "Failed reading YouTube response.".to_string();
            };
            let scope = body
                .find("\"videoDetails\":{")
                .map(|i| &body[i..])
                .unwrap_or(&body);
            let grab = |pat: &str| -> Option<String> {
                Regex::new(pat)
                    .ok()?
                    .captures(scope)
                    .map(|c| c[1].replace("\\\"", "\"").replace("\\/", "/"))
            };
            let mut lines = Vec::new();
            if let Some(t) = grab(r#""title":"([^"]+)""#) {
                lines.push(format!("Title: {t}"));
            }
            if let Some(c) = grab(r#""ownerChannelName":"([^"]+)""#) {
                lines.push(format!("Channel: {c}"));
            }
            if let Some(v) = grab(r#""viewCount":"(\d+)""#) {
                lines.push(format!("Views: {v}"));
            }
            if let Some(d) = grab(r#""lengthSeconds":"(\d+)""#) {
                if let Ok(sec) = d.parse::<u64>() {
                    lines.push(format!("Duration: {}:{:02}", sec / 60, sec % 60));
                }
            }
            if let Some(l) = grab(r#""label":"([0-9,]+ likes)""#) {
                lines.push(format!("Likes: {l}"));
            }
            if lines.is_empty() {
                "Could not extract video info.".to_string()
            } else {
                lines.join("\n")
            }
        }
        "trending" => {
            let region = params
                .get("region")
                .and_then(|v| v.as_str())
                .unwrap_or("TR")
                .trim()
                .to_uppercase();
            let url = format!("https://www.youtube.com/feed/trending?gl={region}");
            let Ok(client) = yt_client() else {
                return "HTTP client error.".to_string();
            };
            let Ok(resp) = client
                .get(&url)
                .header("Accept-Language", "en-US,en;q=0.9")
                .send()
                .await
            else {
                return format!("Could not fetch trending videos for {region}.");
            };
            let body = resp.text().await.unwrap_or_default();
            let re_title = Regex::new(r#""title":\{"runs":\[\{"text":"([^"]{5,120})"\}\]"#).unwrap();
            let mut seen = HashSet::new();
            let mut titles = Vec::new();
            for cap in re_title.captures_iter(&body) {
                let t = cap[1].to_string();
                if seen.insert(t.clone()) {
                    titles.push(t);
                    if titles.len() >= 8 {
                        break;
                    }
                }
            }
            if titles.is_empty() {
                format!("No trending videos found in {region}.")
            } else {
                let mut out = format!("Top trending videos in {region}:");
                for (i, t) in titles.iter().enumerate() {
                    out.push_str(&format!("\n{}. {t}", i + 1));
                }
                ui.show_content(&format!("YOUTUBE TRENDING ({region})"), &out);
                out
            }
        }
        _ => format!("Unknown YouTube action: '{action}'. Available: play, summarize, get_info, trending."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_caption_tracks_nested_json_array() {
        let html = r#"{"captions":{"playerCaptionsTracklistRenderer":{"captionTracks":[{"baseUrl":"https://ex.com?x=1","name":{"runs":[{"text":"English [Auto]"}]},"languageCode":"en"}]}}}"#;
        let arr_str = extract_json_array_after(html, "\"captionTracks\":").expect("array");
        let parsed: Value = serde_json::from_str(&arr_str).expect("valid json array");
        assert_eq!(parsed.as_array().unwrap().len(), 1);
    }
}
