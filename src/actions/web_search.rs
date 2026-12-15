//! 1:1 port of `actions/web_search.py` (Gemini grounded search + DuckDuckGo HTML fallback).

use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use crate::core::gemini_rest;
use crate::ui::UiBridge;

#[derive(Debug, Clone)]
pub struct SearchItem {
    pub title: String,
    pub snippet: String,
    pub url: String,
    pub source: String,
}

pub(crate) fn decode_html_entities(s: &str) -> String {
    let decoded = s
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lsquo;", "\u{2018}")
        .replace("&rsquo;", "\u{2019}")
        .replace("&ldquo;", "\u{201C}")
        .replace("&rdquo;", "\u{201D}")
        .replace("&ndash;", "\u{2013}")
        .replace("&mdash;", "\u{2014}")
        .replace("&hellip;", "...")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">");

    // Numeric decimal &#NNN; and hex &#xHHH; references
    let re_dec = Regex::new(r"&#(\d{1,7});").unwrap();
    let after_dec = re_dec.replace_all(&decoded, |caps: &regex::Captures| {
        caps[1]
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_else(|| caps[0].to_string())
    });
    let re_hex = Regex::new(r"(?i)&#x([0-9a-f]{1,6});").unwrap();
    let after_hex = re_hex.replace_all(&after_dec, |caps: &regex::Captures| {
        u32::from_str_radix(&caps[1], 16)
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_else(|| caps[0].to_string())
    });
    // Decode &amp; last so double-encoded strings decode cleanly once.
    after_hex.replace("&amp;", "&")
}

fn strip_html(s: &str) -> String {
    let re_tag = Regex::new(r"<[^>]+>").unwrap();
    let plain = re_tag.replace_all(s, "");
    decode_html_entities(&plain)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub async fn ddg_text_items(query: &str, max_results: usize) -> Vec<SearchItem> {
    let url = format!(
        "https://html.duckduckgo.com/html/?q={}",
        urlencoding::encode(query)
    );
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/124.0.0.0 Safari/537.36")
        .build()
    else {
        return Vec::new();
    };
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(html) = resp.text().await else {
        return Vec::new();
    };

    let re_link = Regex::new(r#"(?s)class="result__a"[^>]*href="([^"]+)"[^>]*>(.*?)</a>"#).unwrap();
    let re_snip = Regex::new(r#"(?s)class="result__snippet"[^>]*>(.*?)</(?:a|div)>"#).unwrap();

    let snips: Vec<String> = re_snip
        .captures_iter(&html)
        .map(|c| strip_html(&c[1]))
        .collect();

    let mut out = Vec::new();
    for (idx, cap) in re_link.captures_iter(&html).enumerate() {
        if out.len() >= max_results {
            break;
        }
        let raw_href = &cap[1];
        let title = strip_html(&cap[2]);
        let snippet = snips.get(idx).cloned().unwrap_or_default();
        let clean_url = if let Some(pos) = raw_href.find("uddg=") {
            let enc = raw_href[pos + 5..].split('&').next().unwrap_or("");
            urlencoding::decode(enc)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| raw_href.to_string())
        } else {
            raw_href.to_string()
        };
        if !title.is_empty() {
            out.push(SearchItem {
                title,
                snippet,
                url: clean_url,
                source: String::new(),
            });
        }
    }
    out
}

pub async fn ddg_news_items(query: &str, max_results: usize) -> Vec<SearchItem> {
    let q = if query.trim().is_empty() {
        "world news today"
    } else {
        query
    };
    ddg_text_items(&format!("{q} news"), max_results).await
}

fn format_ddg(query: &str, items: &[SearchItem]) -> String {
    if items.is_empty() {
        return format!("No results found for: {query}");
    }
    let mut out = format!("Search results for: {query}\n");
    for (i, it) in items.iter().enumerate() {
        out.push_str(&format!(
            "{}. {}\n   {}\n   Source: {}\n\n",
            i + 1,
            it.title,
            it.snippet,
            it.url
        ));
    }
    out.trim().to_string()
}

fn format_news(query: &str, items: &[SearchItem]) -> String {
    if items.is_empty() {
        return format!("No news found for: {query}");
    }
    let mut out = format!("Latest news: {query}\n");
    let mut idx = 0usize;
    for it in items {
        if it.title.trim().is_empty() {
            continue;
        }
        idx += 1;
        let src = if it.source.is_empty() {
            String::new()
        } else {
            format!("  [{}]", it.source)
        };
        let sn: String = it.snippet.chars().take(140).collect();
        out.push_str(&format!("{idx}. {}{src}\n   {sn}\n   {}\n\n", it.title, it.url));
    }
    out.trim().to_string()
}

pub async fn fetch_news_sync(query: &str) -> String {
    let q = query.trim();
    let gem_prompt = if q.is_empty() {
        "top world news today".to_string()
    } else {
        format!("latest news today: {q}")
    };
    let ddg_q = if q.is_empty() { "world news today" } else { q }.to_string();

    let gem_fut = gemini_rest::generate_grounded_search(&gem_prompt);
    let ddg_fut = async move {
        let items = ddg_news_items(&ddg_q, 8).await;
        format_news(&ddg_q, &items)
    };

    tokio::pin!(gem_fut);
    tokio::pin!(ddg_fut);

    let res = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::select! {
            g = &mut gem_fut => {
                if let Ok(t) = g {
                    if t.len() > 60 { return t; }
                }
                ddg_fut.await
            }
            d = &mut ddg_fut => {
                if d.len() > 60 && !d.starts_with("No news") {
                    return d;
                }
                gem_fut.await.unwrap_or(d)
            }
        }
    })
    .await;

    match res {
        Ok(text) if text.len() > 20 => text,
        _ => format!("No news found for: {q}"),
    }
}

pub async fn run(params: &Value, ui: &UiBridge) -> String {
    let query = params
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let items: Vec<String> = params
        .get("items")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut mode = params
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("search")
        .trim()
        .to_lowercase();
    let aspect = {
        let a = params
            .get("aspect")
            .and_then(|v| v.as_str())
            .unwrap_or("general")
            .trim();
        if a.is_empty() { "general" } else { a }.to_string()
    };

    if query.is_empty() && items.is_empty() {
        return "Please provide a search query.".to_string();
    }
    if !items.is_empty() && mode != "compare" {
        mode = "compare".to_string();
    }

    let label = if !query.is_empty() {
        query.clone()
    } else {
        items.join(", ")
    };
    ui.write_log(&format!("[Search:{mode}] {label}"));

    let result = match mode.as_str() {
        "news" => fetch_news_sync(&query).await,
        "research" => {
            let prompt = format!(
                "Comprehensive, detailed explanation of: {query}. Include background context, key facts, current state, and important nuances."
            );
            match gemini_rest::generate_grounded_search(&prompt).await {
                Ok(t) => t,
                Err(_) => format_ddg(&query, &ddg_text_items(&query, 10).await),
            }
        }
        "price" => {
            let prompt = format!("current price of {query} — how much does it cost today");
            match gemini_rest::generate_grounded_search(&prompt).await {
                Ok(t) => t,
                Err(_) => format_ddg(&query, &ddg_text_items(&format!("{query} price buy"), 6).await),
            }
        }
        "compare" if !items.is_empty() => {
            let prompt = format!(
                "Compare {} in terms of {aspect}. Give specific facts and data.",
                items.join(", ")
            );
            match gemini_rest::generate_grounded_search(&prompt).await {
                Ok(t) => t,
                Err(_) => {
                    let mut out = format!(
                        "Comparison — {}\n{}",
                        aspect.to_uppercase(),
                        "─".repeat(40)
                    );
                    for item in &items {
                        out.push_str(&format!("\n▸ {item}"));
                        for r in ddg_text_items(&format!("{item} {aspect}"), 3).await.into_iter().take(2) {
                            out.push_str(&format!("\n  • {}\n    {}", r.snippet, r.url));
                        }
                    }
                    out
                }
            }
        }
        _ => match gemini_rest::generate_grounded_search(&query).await {
            Ok(t) => t,
            Err(_) => format_ddg(&query, &ddg_text_items(&query, 6).await),
        },
    };

    if !result.is_empty() && !result.starts_with("No results") && !result.starts_with("Search failed") {
        let short_q: String = label.chars().take(38).collect();
        let panel_title = if !short_q.is_empty() {
            format!("{} — {short_q}", mode.to_uppercase())
        } else {
            mode.to_uppercase()
        };
        ui.show_content(&panel_title, &result);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_entities_decode_apostrophes_and_quotes() {
        let raw = "It&#39;s &apos;fine&apos; &amp; &ldquo;great&rdquo;&mdash;don&rsquo;t skip &#x27;hex&#x27;";
        let dec = decode_html_entities(raw);
        assert_eq!(
            dec,
            "It's 'fine' & \u{201C}great\u{201D}\u{2014}don\u{2019}t skip 'hex'"
        );
    }
}
