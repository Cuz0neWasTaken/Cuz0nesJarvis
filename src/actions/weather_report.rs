//! 1:1 port of `actions/weather_report.py`.

use serde_json::Value;

use crate::ui::UiBridge;

pub fn run(params: &Value, ui: &UiBridge) -> String {
    let city = params
        .get("city")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if city.is_empty() {
        let msg = "Sir, the city is missing for the weather report.".to_string();
        ui.write_log(&format!("JARVIS: {msg}"));
        return msg;
    }
    let when = params
        .get("time")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("today");

    let q = format!("weather in {city} {when}");
    let url = format!(
        "https://www.google.com/search?q={}",
        urlencoding::encode(&q).replace("%20", "+")
    );
    match open::that(&url) {
        Ok(()) => {
            let msg = format!("Showing the weather for {city}, {when}, sir.");
            ui.write_log(&format!("JARVIS: {msg}"));
            msg
        }
        Err(e) => {
            let msg = format!("Sir, I couldn't open the browser for the weather report: {e}");
            ui.write_log(&format!("JARVIS: {msg}"));
            msg
        }
    }
}
