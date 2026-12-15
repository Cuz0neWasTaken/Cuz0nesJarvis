//! 1:1 port of `actions/send_message.py` (WhatsApp, Telegram, Signal, Discord, Instagram, Messenger).

use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::actions::win_input;
use crate::ui::UiBridge;

fn open_desktop_app(app_name: &str) {
    win_input::press_key("win");
    thread::sleep(Duration::from_millis(500));
    win_input::paste_text(app_name);
    thread::sleep(Duration::from_millis(600));
    win_input::press_key("enter");
    thread::sleep(Duration::from_millis(2400));
}

fn search_in_app(query: &str) {
    win_input::hotkey(&["ctrl", "f"]);
    thread::sleep(Duration::from_millis(500));
    win_input::clear_and_paste(query);
    thread::sleep(Duration::from_millis(1000));
}

pub fn run(params: &Value, ui: &UiBridge) -> String {
    let receiver = params
        .get("receiver")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if receiver.is_empty() {
        return "Please specify a recipient.".to_string();
    }
    let message = params
        .get("message_text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if message.is_empty() {
        return "Please specify the message content.".to_string();
    }
    let platform = params
        .get("platform")
        .and_then(|v| v.as_str())
        .unwrap_or("whatsapp")
        .trim();
    let pl = platform.to_lowercase();

    ui.write_log(&format!("[msg] {platform} → {receiver}"));

    let result = if pl.contains("instagram") || pl == "ig" || pl.contains("insta") {
        if open::that("https://www.instagram.com/direct/new/").is_err() {
            return "Could not open Instagram in browser.".to_string();
        }
        thread::sleep(Duration::from_secs(4));
        win_input::paste_text(receiver);
        thread::sleep(Duration::from_millis(1500));
        win_input::press_key("down");
        thread::sleep(Duration::from_millis(300));
        win_input::press_key("enter");
        thread::sleep(Duration::from_millis(400));
        for _ in 0..4 {
            win_input::press_key("tab");
            thread::sleep(Duration::from_millis(150));
        }
        win_input::press_key("enter");
        thread::sleep(Duration::from_secs(2));
        win_input::paste_text(message);
        thread::sleep(Duration::from_millis(200));
        win_input::press_key("enter");
        format!("Message sent to {receiver} via Instagram.")
    } else if pl.contains("messenger") || pl.contains("facebook") || pl == "fb" {
        if open::that("https://www.messenger.com/").is_err() {
            return "Could not open Messenger in browser.".to_string();
        }
        thread::sleep(Duration::from_secs(4));
        search_in_app(receiver);
        thread::sleep(Duration::from_millis(500));
        win_input::press_key("down");
        thread::sleep(Duration::from_millis(300));
        win_input::press_key("enter");
        thread::sleep(Duration::from_secs(1));
        win_input::paste_text(message);
        thread::sleep(Duration::from_millis(200));
        win_input::press_key("enter");
        format!("Message sent to {receiver} via Messenger.")
    } else {
        let app_name = if pl.contains("whatsapp") || pl == "wp" || pl.contains("wapp") {
            "WhatsApp".to_string()
        } else if pl.contains("telegram") || pl == "tg" {
            "Telegram".to_string()
        } else if pl.contains("signal") {
            "Signal".to_string()
        } else if pl.contains("discord") {
            "Discord".to_string()
        } else {
            platform.to_string()
        };
        open_desktop_app(&app_name);
        thread::sleep(Duration::from_secs(1));
        search_in_app(receiver);
        win_input::press_key("enter");
        thread::sleep(Duration::from_millis(800));
        win_input::paste_text(message);
        thread::sleep(Duration::from_millis(200));
        win_input::press_key("enter");
        format!("Message sent to {receiver} via {app_name}.")
    };

    ui.write_log(&format!("[msg] {result}"));
    result
}
