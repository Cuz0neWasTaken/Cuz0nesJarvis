//! 1:1 port of `actions/flight_finder.py`.

use std::sync::Arc;
use std::time::Duration;

use chrono::{Datelike, Duration as ChronoDur, Local, NaiveDate};
use regex::Regex;
use serde_json::{json, Value};

use crate::actions::browser_control;
use crate::core::gemini_rest::{self, MODEL_FLASH, MODEL_FLASH_LITE};
use crate::core::paths::desktop_dir;
use crate::ui::UiBridge;

async fn parse_date(raw: &str) -> String {
    let s = raw.trim();
    let re_iso = Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap();
    if re_iso.is_match(s) {
        return s.to_string();
    }
    for fmt in ["%d/%m/%Y", "%m/%d/%Y", "%d.%m.%Y", "%d-%m-%Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(s, fmt) {
            return d.format("%Y-%m-%d").to_string();
        }
    }
    let today = Local::now().date_naive();
    let lo = s.to_lowercase();
    if lo.contains("today") || lo.contains("bugün") {
        return today.format("%Y-%m-%d").to_string();
    }
    if lo.contains("tomorrow") || lo.contains("yarın") {
        return (today + ChronoDur::days(1)).format("%Y-%m-%d").to_string();
    }

    let prompt = format!(
        "Today is {}. Convert this date expression to YYYY-MM-DD: '{}'. Return ONLY the date string, nothing else.",
        today.format("%Y-%m-%d"),
        s
    );
    if let Ok(r) = gemini_rest::generate_text(MODEL_FLASH_LITE, &prompt, None).await {
        let trimmed = r.trim();
        if re_iso.is_match(trimmed) {
            return trimmed.to_string();
        }
    }

    // English & Turkish month fallback
    let months = [
        ("january", 1), ("ocak", 1), ("february", 2), ("şubat", 2), ("march", 3), ("mart", 3),
        ("april", 4), ("nisan", 4), ("may", 5), ("mayıs", 5), ("june", 6), ("haziran", 6),
        ("july", 7), ("temmuz", 7), ("august", 8), ("ağustos", 8), ("september", 9), ("eylül", 9),
        ("october", 10), ("ekim", 10), ("november", 11), ("kasım", 11), ("december", 12), ("aralık", 12),
    ];
    let re_day = Regex::new(r"\b(\d{1,2})\b").unwrap();
    for (mname, mnum) in months {
        if lo.contains(mname) {
            let day: u32 = re_day
                .captures(&lo)
                .and_then(|c| c[1].parse().ok())
                .unwrap_or(1)
                .clamp(1, 28);
            let yr = if mnum < today.month() {
                today.year() + 1
            } else {
                today.year()
            };
            if let Some(d) = NaiveDate::from_ymd_opt(yr, mnum, day) {
                return d.format("%Y-%m-%d").to_string();
            }
        }
    }
    today.format("%Y-%m-%d").to_string()
}

pub async fn run(params: &Value, ui: &UiBridge, speak: Arc<dyn Fn(String) + Send + Sync>) -> String {
    let origin = params
        .get("origin")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let destination = params
        .get("destination")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if origin.is_empty() || destination.is_empty() {
        return "Please provide both origin and destination, sir.".to_string();
    }
    let raw_date = params
        .get("date")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if raw_date.is_empty() {
        return "Please provide a departure date, sir.".to_string();
    }
    let date = parse_date(raw_date).await;
    let ret_date = match params
        .get("return_date")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(rd) => Some(parse_date(rd).await),
        None => None,
    };
    let passengers = params
        .get("passengers")
        .and_then(|v| v.as_i64())
        .unwrap_or(1)
        .max(1);
    let cabin_code = match params
        .get("cabin")
        .and_then(|v| v.as_str())
        .unwrap_or("economy")
        .to_lowercase()
        .as_str()
    {
        "premium" => "2",
        "business" => "3",
        "first" => "4",
        _ => "1",
    };
    let save = params.get("save").and_then(|v| v.as_bool()).unwrap_or(false);

    ui.write_log(&format!("[FlightFinder] {origin} → {destination} on {date}"));
    speak(format!(
        "Searching flights from {origin} to {destination} on {date}, sir."
    ));

    let ret_part = ret_date
        .as_deref()
        .map(|r| format!("+returning+{r}"))
        .unwrap_or_default();
    let url = format!(
        "https://www.google.com/travel/flights?q=Flights+from+{}+to+{}+on+{}{ret_part}&curr=USD&cabin={cabin_code}&adults={passengers}",
        urlencoding::encode(origin),
        urlencoding::encode(destination),
        date
    );

    let _ = browser_control::run(&json!({ "action": "go_to", "url": url }), ui).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    let raw_text = browser_control::run(&json!({ "action": "get_text" }), ui).await;
    if raw_text.trim().is_empty() || raw_text.starts_with("Could not") {
        // Fallback to grounded search if CDP browser wasn't open
        let grounded = gemini_rest::generate_grounded_search(&format!(
            "Flights from {origin} to {destination} on {date} ({passengers} passengers)"
        ))
        .await;
        return match grounded {
            Ok(g) => {
                ui.show_content(&format!("FLIGHTS: {origin} → {destination}"), &g);
                g
            }
            Err(_) => "Could not retrieve flight data, sir. The page may not have loaded.".into(),
        };
    }

    speak("Analysing the results now, sir.".into());
    let cut: String = raw_text.chars().take(12_000).collect();
    let extract_prompt = format!(
        "Extract up to 5 flights from this Google Flights page text as a strict JSON array of objects: \
         [{{\"airline\":\"...\",\"departure\":\"...\",\"arrival\":\"...\",\"duration\":\"...\",\"stops\":0,\"price\":\"...\",\"currency\":\"USD\"}}]. \
         Return ONLY raw JSON array.\n\n{cut}"
    );
    let flights: Vec<Value> = gemini_rest::generate_text(MODEL_FLASH, &extract_prompt, None)
        .await
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<Value>>(&gemini_rest::strip_code_fences(&t)).ok())
        .unwrap_or_default();

    if flights.is_empty() {
        return format!(
            "I couldn't find any flights from {origin} to {destination} on {date}, sir. The page may not have loaded correctly."
        );
    }

    let mut spoken = format!("Here are the top flights from {origin} to {destination} on {date}, sir.");
    let mut cheapest_price = f64::INFINITY;
    let mut cheapest_desc = String::new();
    let mut report = format!(
        "JARVIS Flight Report\nRoute: {origin} → {destination}\nDate: {date}\nPassengers: {passengers}\n{}\n",
        "─".repeat(48)
    );

    for (i, fl) in flights.iter().take(5).enumerate() {
        let airline = fl.get("airline").and_then(|v| v.as_str()).unwrap_or("Unknown");
        let dep = fl.get("departure").and_then(|v| v.as_str()).unwrap_or("?");
        let arr = fl.get("arrival").and_then(|v| v.as_str()).unwrap_or("?");
        let dur = fl.get("duration").and_then(|v| v.as_str()).unwrap_or("");
        let stops = fl.get("stops").and_then(|v| v.as_i64()).unwrap_or(0);
        let price = fl.get("price").and_then(|v| v.as_str()).unwrap_or("");
        let cur = fl.get("currency").and_then(|v| v.as_str()).unwrap_or("USD");
        let stops_txt = if stops == 0 {
            "non-stop".to_string()
        } else {
            format!("{stops} stop(s)")
        };
        let price_txt = if price.is_empty() {
            "price unavailable".to_string()
        } else {
            format!("{price} {cur}")
        };
        spoken.push_str(&format!(
            " Option {}: {airline}, departing {dep}, arriving {arr}, {stops_txt}, {price_txt}.",
            i + 1
        ));
        report.push_str(&format!(
            "{}. {airline} | {dep} → {arr} ({dur}) | {stops_txt} | {price_txt}\n",
            i + 1
        ));
        // Preserve decimal points (`$1,234.50` -> `1234.50`) for accurate cheapest comparison.
        let num_str: String = price
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(p) = num_str.parse::<f64>() {
            if p > 0.0 && p < cheapest_price {
                cheapest_price = p;
                cheapest_desc = format!(" The cheapest option is {airline} at {price} {cur}.");
            }
        }
    }
    spoken.push_str(&cheapest_desc);
    ui.show_content(&format!("FLIGHTS: {origin} → {destination}"), &report);

    if save {
        let clean_seg = |s: &str| -> String {
            let out: String = s
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let trimmed = out.trim_matches('_');
            if trimmed.is_empty() { "loc".into() } else { trimmed.into() }
        };
        let ts = Local::now().format("%Y%m%d_%H%M%S");
        let fname = format!(
            "flights_{}_{}_{ts}.txt",
            clean_seg(origin),
            clean_seg(destination)
        );
        let p = desktop_dir().join(fname);
        let _ = std::fs::write(&p, &report);
        let _ = open::that(&p);
        spoken.push_str(&format!(" Results saved to Desktop: {}", p.display()));
    }
    spoken
}
