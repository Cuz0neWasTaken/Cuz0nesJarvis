//! Unified tool dispatcher for all 22 JARVIS Gemini Live tools.

pub mod background_monitor;
pub mod browser_control;
pub mod code_helper;
pub mod computer_control;
pub mod computer_settings;
pub mod desktop;
pub mod dev_agent;
pub mod file_controller;
pub mod file_processor;
pub mod flight_finder;
pub mod game_updater;
pub mod lock_in_mode;
pub mod open_app;
pub mod proactive;
pub mod reminder;
pub mod screen_processor;
pub mod send_message;
pub mod system_monitor;
pub mod weather_report;
pub mod web_search;
pub mod win_input;
pub mod youtube_video;

use std::sync::Arc;
use chrono::Local;
use serde_json::Value;

use crate::ui::UiBridge;

/// Returns the live local date, time, day of week, and UTC timezone offset.
pub fn current_time_report() -> String {
    let now = Local::now();
    format!(
        "Current local time: {} ({}) | Date: {} | Timezone: UTC{}",
        now.format("%I:%M:%S %p"),
        now.format("%H:%M:%S"),
        now.format("%A, %B %d, %Y"),
        now.format("%:z")
    )
}

pub async fn dispatch_tool(
    name: &str,
    args: &Value,
    ui: &UiBridge,
    speak: Arc<dyn Fn(String) + Send + Sync>,
) -> String {
    match name {
        "get_current_time" => current_time_report(),
        "open_app" => {
            let a = args.clone();
            let u = ui.clone();
            tokio::task::spawn_blocking(move || open_app::run(&a, &u))
                .await
                .unwrap_or_else(|e| format!("open_app failed: {e}"))
        }
        "web_search" => web_search::run(args, ui).await,
        "system_status" => tokio::task::spawn_blocking(system_monitor::get_system_status_json)
            .await
            .map(|v| v.to_string())
            .unwrap_or_else(|e| format!("system_status failed: {e}")),
        "weather_report" => weather_report::run(args, ui),
        "send_message" => {
            let a = args.clone();
            let u = ui.clone();
            tokio::task::spawn_blocking(move || send_message::run(&a, &u))
                .await
                .unwrap_or_else(|e| format!("send_message failed: {e}"))
        }
        "reminder" => {
            let a = args.clone();
            let u = ui.clone();
            tokio::task::spawn_blocking(move || reminder::run(&a, &u))
                .await
                .unwrap_or_else(|e| format!("reminder failed: {e}"))
        }
        "youtube_video" => youtube_video::run(args, ui).await,
        "computer_settings" => computer_settings::run(args, ui).await,
        "browser_control" => browser_control::run(args, ui).await,
        "file_controller" => {
            let a = args.clone();
            let u = ui.clone();
            tokio::task::spawn_blocking(move || file_controller::run(&a, &u))
                .await
                .unwrap_or_else(|e| format!("file_controller failed: {e}"))
        }
        "desktop_control" => desktop::run(args, ui).await,
        "code_helper" => code_helper::run(args, ui, speak).await,
        "dev_agent" => dev_agent::run(args, ui, speak).await,
        "computer_control" => computer_control::run(args, ui).await,
        "game_updater" => game_updater::run(args, ui, speak).await,
        "flight_finder" => flight_finder::run(args, ui, speak).await,
        "file_processor" => file_processor::run(args, ui).await,
        "lock_in_mode" => lock_in_mode::run(args, ui),
        "manage_monitor" => {
            let act = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let topic = args
                .get("topic")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            match act.as_str() {
                "add" if !topic.is_empty() => background_monitor::add_monitor(topic),
                "remove" if !topic.is_empty() => background_monitor::remove_monitor(topic),
                "list" => {
                    let list = background_monitor::list_monitors();
                    if list.is_empty() {
                        "No topics are being monitored.".to_string()
                    } else {
                        format!("Monitoring: {}", list.join(", "))
                    }
                }
                _ => "Specify action (add/remove/list) and a topic.".to_string(),
            }
        }
        other => format!("Unknown tool: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_time_tool_and_declaration_present() {
        let rep = current_time_report();
        assert!(rep.contains("Current local time:"));
        assert!(rep.contains("UTC"));

        let decls = crate::core::gemini_live::tool_declarations();
        let arr = decls.as_array().expect("tool_declarations must be an array");
        assert_eq!(arr.len(), 24);
        assert!(arr
            .iter()
            .any(|t| t.get("name").and_then(|v| v.as_str()) == Some("get_current_time")));
    }
}
