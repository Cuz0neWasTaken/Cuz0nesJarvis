//! Full 1:1 Rust port of `main.py` (`JarvisLive`) using Gemini Live
//! `BidiGenerateContent` WebSocket (`v1beta`), native WASAPI audio via `cpal`,
//! all 22 exact function declarations, two-phase morning briefing, vision injection,
//! session summaries, system/topic/proactive monitors, and dashboard command/audio relay.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use base64::Engine;
use chrono::{Local, NaiveDate};
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use regex::Regex;
use serde_json::{json, Value};
use tokio::sync::{mpsc, Notify};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::actions::background_monitor;
use crate::actions::proactive::ProactiveEngine;
use crate::actions::screen_processor::{capture_camera_jpeg, capture_screen_jpeg};
use crate::actions::system_monitor::SystemMonitor;
use crate::actions::web_search;
use crate::core::audio::{start_mic_capture, AudioPlayback};
use crate::core::gemini_rest::{self, MODEL_FLASH};
use crate::core::version::DEFAULT_PROMPT;
use crate::dashboard::server::DashboardHandle;
use crate::memory::{config_manager, memory_manager};
use crate::telegram::TelegramHandle;
use crate::ui::UiBridge;

pub const LIVE_MODEL: &str = "models/gemini-2.5-flash-native-audio-preview-12-2025";

pub fn clean_transcript(text: &str) -> String {
    let re_ctrl = Regex::new(r"(?i)<ctrl\d+>").unwrap();
    let s = re_ctrl.replace_all(text, "");
    s.chars()
        .filter(|&c| {
            let cp = c as u32;
            !(cp <= 0x08 || (cp >= 0x0b && cp <= 0x1f))
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Exact 22 tool declarations matching Python `main.py` `TOOL_DECLARATIONS`.
pub fn tool_declarations() -> Value {
    json!([
        {
            "name": "open_app",
            "description": "Opens any application on the computer. Use this whenever the user asks to open, launch, or start any app, website, or program. Always call this tool — never just say you opened it.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "app_name": { "type": "STRING", "description": "Exact name of the application (e.g. 'WhatsApp', 'Chrome', 'Spotify')" }
                },
                "required": ["app_name"]
            }
        },
        {
            "name": "web_search",
            "description": "Searches the web. Use for ANY question about current facts, events, prices, or topics — always prefer this over guessing. Modes: 'search' (default), 'news' (latest headlines on a topic), 'research' (deep comprehensive answer), 'price' (product cost lookup), 'compare' (side-by-side comparison of items).",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "query":  { "type": "STRING", "description": "Search query or topic" },
                    "mode":   { "type": "STRING", "description": "search | news | research | price | compare" },
                    "items":  { "type": "ARRAY", "items": { "type": "STRING" }, "description": "Items to compare (compare mode)" },
                    "aspect": { "type": "STRING", "description": "Comparison aspect: price | specs | reviews | features" }
                },
                "required": ["query"]
            }
        },
        {
            "name": "system_status",
            "description": "Returns real-time system metrics: CPU usage, RAM, GPU load, CPU temperature, uptime, and process count. Use when the user asks about computer performance, temperature, memory, or resource usage.",
            "parameters": { "type": "OBJECT", "properties": {} }
        },
        {
            "name": "weather_report",
            "description": "Gives the weather report to user",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "city": { "type": "STRING", "description": "City name" }
                },
                "required": ["city"]
            }
        },
        {
            "name": "send_message",
            "description": "Sends a text message via WhatsApp, Telegram, or other messaging platform.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "receiver":     { "type": "STRING", "description": "Recipient contact name" },
                    "message_text": { "type": "STRING", "description": "The message to send" },
                    "platform":     { "type": "STRING", "description": "Platform: WhatsApp, Telegram, etc." }
                },
                "required": ["receiver", "message_text", "platform"]
            }
        },
        {
            "name": "reminder",
            "description": "Sets a timed reminder using Task Scheduler.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "date":    { "type": "STRING", "description": "Date in YYYY-MM-DD format" },
                    "time":    { "type": "STRING", "description": "Time in HH:MM format (24h)" },
                    "message": { "type": "STRING", "description": "Reminder message text" }
                },
                "required": ["date", "time", "message"]
            }
        },
        {
            "name": "youtube_video",
            "description": "Controls YouTube. Use for: playing videos, summarizing a video's content, getting video info, or showing trending videos.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action": { "type": "STRING", "description": "play | summarize | get_info | trending (default: play)" },
                    "query":  { "type": "STRING", "description": "Search query for play action" },
                    "save":   { "type": "BOOLEAN", "description": "Save summary to Notepad (summarize only)" },
                    "region": { "type": "STRING", "description": "Country code for trending e.g. TR, US" },
                    "url":    { "type": "STRING", "description": "Video URL for get_info/summarize action" }
                },
                "required": []
            }
        },
        {
            "name": "screen_process",
            "description": "Captures the screen or webcam image and lets you analyze it. MUST be called when user asks what is on screen, what you see, look at camera, analyze my screen, etc. You have NO visual ability without this tool. After the image is captured it is sent directly to you — describe what you see and answer the user's question. When using camera: the live view stays open until user says close it or calls close_camera.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "angle": { "type": "STRING", "description": "'screen' to capture display, 'camera' for webcam. Default: 'screen'" },
                    "text":  { "type": "STRING", "description": "The question or instruction about the captured image" }
                },
                "required": ["text"]
            }
        },
        {
            "name": "close_camera",
            "description": "Closes the live camera view shown on screen. Call when user says: close camera, stop camera, turn off camera, kamerayı kapat, kapat, creepy, etc.",
            "parameters": { "type": "OBJECT", "properties": {}, "required": [] }
        },
        {
            "name": "computer_settings",
            "description": "Controls the computer: volume, brightness, window management, keyboard shortcuts, typing text on screen, closing apps, fullscreen, dark mode, WiFi, restart, shutdown, scrolling, tab management, zoom, screenshots, lock screen, refresh/reload page. Use for ANY single computer control command.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action":      { "type": "STRING", "description": "The action to perform" },
                    "description": { "type": "STRING", "description": "Natural language description of what to do" },
                    "value":       { "type": "STRING", "description": "Optional value: volume level, text to type, etc." },
                    "confirmed":   { "type": "STRING", "description": "Confirmation flag ('yes') for restart/shutdown" }
                },
                "required": []
            }
        },
        {
            "name": "browser_control",
            "description": "Controls any web browser. Use for: opening websites, searching the web, clicking elements, filling forms, scrolling, screenshots, navigation, any web-based task.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action":      { "type": "STRING", "description": "go_to | search | click | type | scroll | fill_form | smart_click | smart_type | get_text | get_url | press | new_tab | close_tab | screenshot | back | forward | reload | switch | list_browsers | close | close_all" },
                    "browser":     { "type": "STRING", "description": "Target browser: chrome | edge | firefox | opera | operagx | brave | vivaldi | safari" },
                    "url":         { "type": "STRING", "description": "URL for go_to / new_tab action" },
                    "query":       { "type": "STRING", "description": "Search query for search action" },
                    "engine":      { "type": "STRING", "description": "Search engine: google | bing | duckduckgo | yandex (default: google)" },
                    "selector":    { "type": "STRING", "description": "CSS selector for click/type" },
                    "text":        { "type": "STRING", "description": "Text to click or type" },
                    "description": { "type": "STRING", "description": "Element description for smart_click/smart_type" },
                    "direction":   { "type": "STRING", "description": "up | down for scroll" },
                    "amount":      { "type": "INTEGER", "description": "Scroll amount in pixels (default: 500)" },
                    "key":         { "type": "STRING", "description": "Key name for press action" },
                    "path":        { "type": "STRING", "description": "Save path for screenshot" },
                    "incognito":   { "type": "BOOLEAN", "description": "Open in private/incognito mode" },
                    "clear_first": { "type": "BOOLEAN", "description": "Clear field before typing (default: true)" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "file_controller",
            "description": "Manages files and folders: list, create, delete, move, copy, rename, read, write, find, disk usage.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action":      { "type": "STRING", "description": "list | create_file | create_folder | delete | move | copy | rename | read | write | find | largest | disk_usage | organize_desktop | info" },
                    "path":        { "type": "STRING", "description": "File/folder path or shortcut: desktop, downloads, documents, home" },
                    "destination": { "type": "STRING", "description": "Destination path for move/copy" },
                    "new_name":    { "type": "STRING", "description": "New name for rename" },
                    "content":     { "type": "STRING", "description": "Content for create_file/write" },
                    "name":        { "type": "STRING", "description": "File name to search for" },
                    "extension":   { "type": "STRING", "description": "File extension to search (e.g. .pdf)" },
                    "count":       { "type": "INTEGER", "description": "Number of results for largest" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "desktop_control",
            "description": "Controls the desktop: wallpaper, organize, clean, list, stats.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action": { "type": "STRING", "description": "wallpaper | wallpaper_url | current_wallpaper | organize | clean | list | stats | task" },
                    "path":   { "type": "STRING", "description": "Image path for wallpaper" },
                    "url":    { "type": "STRING", "description": "Image URL for wallpaper_url" },
                    "mode":   { "type": "STRING", "description": "by_type or by_date for organize" },
                    "task":   { "type": "STRING", "description": "Natural language desktop task" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "code_helper",
            "description": "Writes, edits, explains, runs, or builds code files.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action":      { "type": "STRING", "description": "write | edit | explain | run | build | optimize | screen_debug | auto" },
                    "description": { "type": "STRING", "description": "What the code should do or what change to make" },
                    "language":    { "type": "STRING", "description": "Programming language (default: python)" },
                    "output_path": { "type": "STRING", "description": "Where to save the file" },
                    "file_path":   { "type": "STRING", "description": "Path to existing file for edit/explain/run/build" },
                    "code":        { "type": "STRING", "description": "Raw code string for explain" },
                    "args":        { "type": "STRING", "description": "CLI arguments for run/build" },
                    "timeout":     { "type": "INTEGER", "description": "Execution timeout in seconds (default: 30)" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "dev_agent",
            "description": "Builds complete multi-file projects from scratch: plans, writes files, installs deps, opens VSCode, runs and fixes errors.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "description":  { "type": "STRING", "description": "What the project should do" },
                    "language":     { "type": "STRING", "description": "Programming language (default: python)" },
                    "project_name": { "type": "STRING", "description": "Optional project folder name" },
                    "timeout":      { "type": "INTEGER", "description": "Run timeout in seconds (default: 30)" }
                },
                "required": ["description"]
            }
        },
        {
            "name": "computer_control",
            "description": "Direct computer control: type, click, hotkeys, scroll, move mouse, screenshots, find elements on screen.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action":      { "type": "STRING", "description": "type | smart_type | click | double_click | right_click | hotkey | press | scroll | move | drag | copy | paste | screenshot | wait | clear_field | focus_window | screen_find | screen_click | random_data | user_data" },
                    "text":        { "type": "STRING", "description": "Text to type or paste" },
                    "x":           { "type": "INTEGER", "description": "X coordinate" },
                    "y":           { "type": "INTEGER", "description": "Y coordinate" },
                    "keys":        { "type": "STRING", "description": "Key combination e.g. 'ctrl+c'" },
                    "key":         { "type": "STRING", "description": "Single key e.g. 'enter'" },
                    "direction":   { "type": "STRING", "description": "up | down | left | right" },
                    "amount":      { "type": "INTEGER", "description": "Scroll amount (default: 3)" },
                    "seconds":     { "type": "NUMBER",  "description": "Seconds to wait" },
                    "title":       { "type": "STRING",  "description": "Window title for focus_window" },
                    "description": { "type": "STRING",  "description": "Element description for screen_find/screen_click" },
                    "type":        { "type": "STRING",  "description": "Data type for random_data" },
                    "field":       { "type": "STRING",  "description": "Field for user_data: name|email|city" },
                    "clear_first": { "type": "BOOLEAN", "description": "Clear field before typing (default: true)" },
                    "path":        { "type": "STRING",  "description": "Save path for screenshot" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "game_updater",
            "description": "THE ONLY tool for ANY Steam or Epic Games request. Use for: installing, downloading, updating games, listing installed games, checking download status, scheduling updates.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action":    { "type": "STRING", "description": "update | install | list | download_status | schedule | cancel_schedule | schedule_status (default: update)" },
                    "platform":  { "type": "STRING", "description": "steam | epic | both (default: both)" },
                    "game_name": { "type": "STRING", "description": "Game name (partial match supported)" },
                    "app_id":    { "type": "STRING", "description": "Steam AppID for install (optional)" },
                    "hour":      { "type": "INTEGER", "description": "Hour for scheduled update 0-23 (default: 3)" },
                    "minute":    { "type": "INTEGER", "description": "Minute for scheduled update 0-59 (default: 0)" },
                    "shutdown_when_done": { "type": "BOOLEAN", "description": "Shut down PC when download finishes" }
                },
                "required": []
            }
        },
        {
            "name": "flight_finder",
            "description": "Searches Google Flights and speaks the best options.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "origin":      { "type": "STRING", "description": "Departure city or airport code" },
                    "destination": { "type": "STRING", "description": "Arrival city or airport code" },
                    "date":        { "type": "STRING", "description": "Departure date (any format)" },
                    "return_date": { "type": "STRING", "description": "Return date for round trips" },
                    "passengers":  { "type": "INTEGER", "description": "Number of passengers (default: 1)" },
                    "cabin":       { "type": "STRING", "description": "economy | premium | business | first" },
                    "save":        { "type": "BOOLEAN", "description": "Save results to Notepad" }
                },
                "required": ["origin", "destination", "date"]
            }
        },
        {
            "name": "manage_monitor",
            "description": "Add, remove, or list background monitoring topics. JARVIS checks these topics once a day and alerts the user when there is a new development.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action": { "type": "STRING", "description": "add | remove | list" },
                    "topic":  { "type": "STRING", "description": "Topic to monitor or stop monitoring" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "shutdown_jarvis",
            "description": "Shuts down the assistant completely when the user explicitly says goodbye or asks to close Jarvis.",
            "parameters": { "type": "OBJECT", "properties": {} }
        },
        {
            "name": "file_processor",
            "description": "Processes any file uploaded or dropped onto the interface: images, PDFs, Word docs, text, CSV/Excel, JSON/XML, code, audio, video, archives, presentations.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "file_path":   { "type": "STRING", "description": "Full path to the uploaded file. Leave empty to use currently uploaded file." },
                    "action":      { "type": "STRING", "description": "Action to perform on the file" },
                    "instruction": { "type": "STRING", "description": "Free-form instruction" },
                    "format":      { "type": "STRING", "description": "Target conversion format" },
                    "width":       { "type": "INTEGER", "description": "Target width for image resize" },
                    "height":      { "type": "INTEGER", "description": "Target height for image resize" },
                    "scale":       { "type": "NUMBER",  "description": "Scale factor for image resize" },
                    "quality":     { "type": "INTEGER", "description": "Quality 1-100" },
                    "start":       { "type": "STRING",  "description": "Trim start" },
                    "end":         { "type": "STRING",  "description": "Trim end" },
                    "timestamp":   { "type": "STRING",  "description": "Frame extraction timestamp" },
                    "column":      { "type": "STRING",  "description": "CSV column" },
                    "value":       { "type": "STRING",  "description": "Filter value" },
                    "condition":   { "type": "STRING",  "description": "equals|contains|gt|lt" },
                    "ascending":   { "type": "BOOLEAN", "description": "Sort ascending" },
                    "save":        { "type": "BOOLEAN", "description": "Save result" },
                    "destination": { "type": "STRING",  "description": "Archive extract folder" }
                },
                "required": []
            }
        },
        {
            "name": "get_current_time",
            "description": "Returns the exact current live local date, time (12-hour and 24-hour), day of week, and timezone offset right now. ALWAYS call this tool whenever the user asks what time or date it is, or before setting a relative reminder ('in 10 minutes'). Never rely on the session start time.",
            "parameters": { "type": "OBJECT", "properties": {}, "required": [] }
        },
        {
            "name": "lock_in_mode",
            "description": "Enters or exits Lock In Mode. Turns the entire UI full red and responds with 'At your service, sir.' Call whenever user says 'Jarvis enter lock in mode' (even with commas or punctuation) or 'exit lock in mode'.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "enabled": { "type": "BOOLEAN", "description": "true to enter Lock In Mode (full red), false to exit back to normal UI" }
                },
                "required": ["enabled"]
            }
        },
        {
            "name": "save_memory",
            "description": "Save an important personal fact about the user to long-term memory silently. Values must be in English.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "category": { "type": "STRING", "description": "identity | preferences | projects | relationships | wishes | notes" },
                    "key":      { "type": "STRING", "description": "Short snake_case key" },
                    "value":    { "type": "STRING", "description": "Concise value in English" }
                },
                "required": ["category", "key", "value"]
            }
        }
    ])
}

fn build_setup_message() -> (Value, String) {
    let asst_name = config_manager::get_assistant_name();
    let user_name = config_manager::get_user_name();
    let memory = memory_manager::load_memory();
    let mem_str = memory_manager::format_memory_for_prompt(&memory);

    let now_str = Local::now().format("%A, %B %d, %Y — %I:%M %p").to_string();
    let time_ctx = format!(
        "[SESSION START TIME]\nSession started at: {now_str}\nIMPORTANT: That timestamp is ONLY when this session booted — it goes stale immediately. Whenever the user asks for the current time, date, or day of week, or when calculating relative times/reminders, you MUST call the get_current_time tool first. Never answer with the boot time.\n\n"
    );
    let addr = if !user_name.is_empty() {
        format!("ADDRESS: Always call the user '{user_name}'.")
    } else {
        "ADDRESS: When speaking Turkish → always say \"efendim\". When speaking English → say \"sir\". Never mix languages.".to_string()
    };
    let identity_ctx = format!(
        "[IDENTITY]\nYour name is {asst_name}. Always refer to yourself as {asst_name}.\n{addr}\n\n"
    );

    let mut parts = vec![time_ctx, identity_ctx];
    if !mem_str.is_empty() {
        parts.push(mem_str);
    }
    parts.push(DEFAULT_PROMPT.to_string());
    let full_prompt = parts.join("\n");

    let setup = json!({
        "setup": {
            "model": LIVE_MODEL,
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "speechConfig": {
                    "voiceConfig": {
                        "prebuiltVoiceConfig": { "voiceName": "Charon" }
                    }
                }
            },
            "outputAudioTranscription": {},
            "inputAudioTranscription": {},
            "systemInstruction": {
                "parts": [{ "text": full_prompt }]
            },
            "tools": [{
                "functionDeclarations": tool_declarations()
            }]
        }
    });
    (setup, asst_name)
}

#[derive(Clone)]
struct PendingVision {
    img_bytes: Vec<u8>,
    mime_type: String,
    question: String,
    angle: String,
}

pub async fn run_jarvis_live_loop(
    ui: UiBridge,
    dashboard: DashboardHandle,
    telegram: TelegramHandle,
    mut ui_text_rx: mpsc::UnboundedReceiver<String>,
    mut interrupt_rx: mpsc::UnboundedReceiver<()>,
) {
    let playback = AudioPlayback::start().unwrap_or_else(|e| {
        ui.write_log(&format!("SYS: Audio output unavailable ({e})"));
        AudioPlayback::dummy()
    });

    // Forward real-time speaker RMS to UI orb smoothly
    {
        let ui_rms = ui.clone();
        let pb_rms = playback.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(16)).await;
                let rms = pb_rms.rms();
                let playing = pb_rms.is_playing();
                ui_rms.set_audio_level(rms, playing);
            }
        });
    }

    let is_speaking = Arc::new(AtomicBool::new(false));
    let last_phone_audio: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    let interrupted = Arc::new(AtomicBool::new(false));
    let briefing_sent = Arc::new(AtomicBool::new(false));

    let sys_monitor = Arc::new(Mutex::new(SystemMonitor::new(None)));
    let proactive = Arc::new(Mutex::new(ProactiveEngine::default()));
    let last_user_speech = Arc::new(Mutex::new(Instant::now()));
    let session_log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

    // Start mic capture once for the process lifetime
    let (mic_tx, mut mic_rx) = mpsc::channel::<Vec<u8>>(128);
    let _mic_guard = {
        let sp = is_speaking.clone();
        let pa = last_phone_audio.clone();
        let ui_m = ui.clone();
        match start_mic_capture(
            mic_tx,
            Arc::new(move || {
                let phone_busy = pa
                    .lock()
                    .map(|t| t.elapsed() < Duration::from_millis(600))
                    .unwrap_or(false);
                !sp.load(Ordering::Relaxed) && !ui_m.is_muted() && !phone_busy
            }),
        ) {
            Ok(g) => Some(g),
            Err(e) => {
                ui.write_log(&format!("SYS: Microphone unavailable ({e})"));
                None
            }
        }
    };

    // Wait for API key before connecting
    while !config_manager::is_configured() {
        ui.request_setup();
        tokio::time::sleep(Duration::from_millis(400)).await;
    }

    let mut conn_backoff: u64 = 3;

    loop {
        while !config_manager::is_configured() {
            ui.request_setup();
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        let api_key = match config_manager::get_gemini_key() {
            Some(k) => k,
            None => {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        };

        ui.set_state("THINKING");
        let ws_url = format!(
            "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key={api_key}"
        );

        let connect_res = tokio::time::timeout(Duration::from_secs(15), connect_async(&ws_url)).await;
        let ws_stream = match connect_res {
            Ok(Ok((stream, _))) => stream,
            Ok(Err(e)) => {
                let err_str = e.to_string();
                if err_str.contains("400") || err_str.contains("403") || err_str.contains("1007") {
                    ui.write_log("ERR: API key invalid — please re-enter your key.");
                    ui.set_state("SLEEPING");
                    ui.request_setup();
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    continue;
                }
                ui.write_log(&format!(
                    "NET: Connection failed — retrying in {conn_backoff}s ({err_str})"
                ));
                ui.set_state("SLEEPING");
                dashboard.broadcast(json!({"type": "status", "state": "sleeping"})).await;
                tokio::time::sleep(Duration::from_secs(conn_backoff)).await;
                conn_backoff = (conn_backoff * 2).min(60);
                continue;
            }
            Err(_) => {
                ui.write_log(&format!(
                    "NET: Connection timed out — retrying in {conn_backoff}s."
                ));
                ui.set_state("SLEEPING");
                tokio::time::sleep(Duration::from_secs(conn_backoff)).await;
                conn_backoff = (conn_backoff * 2).min(60);
                continue;
            }
        };

        conn_backoff = 3;
        let (mut ws_write, mut ws_read) = ws_stream.split();
        let (setup_msg, asst_name) = build_setup_message();
        if let Err(e) = ws_write.send(Message::Text(setup_msg.to_string().into())).await {
            ui.write_log(&format!("NET: Failed sending setup ({e})"));
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }

        // Wait briefly for setupComplete
        let mut setup_ok = false;
        if let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_secs(10), ws_read.next()).await {
            if let Message::Text(txt) = msg {
                if txt.contains("setupComplete") {
                    setup_ok = true;
                } else if txt.contains("API key not valid") {
                    ui.write_log("ERR: API key invalid — please re-enter your key.");
                    ui.request_setup();
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    continue;
                }
            } else if let Message::Close(frame) = msg {
                let reason = frame.map(|f| f.reason.to_string()).unwrap_or_default();
                if reason.contains("API key") {
                    ui.write_log("ERR: API key invalid — please re-enter your key.");
                    ui.request_setup();
                } else {
                    ui.write_log(&format!("NET: Session closed during setup ({reason})"));
                }
                tokio::time::sleep(Duration::from_secs(3)).await;
                continue;
            }
        }
        if !setup_ok {
            ui.write_log("SYS: JARVIS connected (awaiting audio stream).");
        } else {
            ui.write_log("SYS: JARVIS online.");
        }

        ui.set_state(if ui.is_muted() { "MUTED" } else { "LISTENING" });
        dashboard.broadcast(json!({"type": "status", "state": "active"})).await;

        let (ws_out_tx, mut ws_out_rx) = mpsc::channel::<Value>(256);
        let turn_done_notify = Arc::new(Notify::new());
        let pending_vision: Arc<Mutex<Option<PendingVision>>> = Arc::new(Mutex::new(None));
        let vision_cam_active = Arc::new(AtomicBool::new(false));
        let vision_close_pending = Arc::new(AtomicBool::new(false));
        let vision_busy = Arc::new(AtomicBool::new(false));
        let vision_last_time = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(10)));

        interrupted.store(false, Ordering::SeqCst);

        // Writer task
        let writer_handle = tokio::spawn(async move {
            while let Some(val) = ws_out_rx.recv().await {
                if ws_write
                    .send(Message::Text(val.to_string().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });

        // Two-phase morning briefing (once per launch)
        if !briefing_sent.swap(true, Ordering::SeqCst) && config_manager::get_brief_enabled() {
            let tx_b = ws_out_tx.clone();
            let ui_b = ui.clone();
            let td_b = turn_done_notify.clone();
            tokio::spawn(async move {
                send_startup_briefing(tx_b, ui_b, td_b).await;
            });
        }

        // System monitor background alerts (10s)
        let sys_task = {
            let sm = sys_monitor.clone();
            let sp = is_speaking.clone();
            let lus = last_user_speech.clone();
            let tx = ws_out_tx.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    let alert = sm.lock().check();
                    if let Some(alert_txt) = alert {
                        if sp.load(Ordering::Relaxed)
                            || lus.lock().elapsed() < Duration::from_secs(10)
                        {
                            continue;
                        }
                        let _ = tx.send(client_text_msg(&alert_txt)).await;
                    }
                }
            })
        };

        // Background topic monitor (5m initial, 30m periodic)
        let topic_task = {
            let sp = is_speaking.clone();
            let lus = last_user_speech.clone();
            let tx = ws_out_tx.clone();
            let ui_t = ui.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(300)).await;
                loop {
                    if !sp.load(Ordering::Relaxed)
                        && lus.lock().elapsed() >= Duration::from_secs(30)
                    {
                        let alerts = background_monitor::check_all().await;
                        let lang = {
                            let l = memory_manager::get_identity_value("language");
                            if l.is_empty() { "English".into() } else { l }
                        };
                        for a in alerts {
                            let msg = format!(
                                "{a}\n\nInform the user about this development naturally in {lang}. One brief sentence only."
                            );
                            let _ = tx.send(client_text_msg(&msg)).await;
                            ui_t.write_log("SYS: Monitor alert sent.");
                            tokio::time::sleep(Duration::from_secs(6)).await;
                        }
                    }
                    tokio::time::sleep(Duration::from_secs(1800)).await;
                }
            })
        };

        // Proactive check-in background task (60s)
        let proactive_task = {
            let pe = proactive.clone();
            let sp = is_speaking.clone();
            let lus = last_user_speech.clone();
            let sl = session_log.clone();
            let tx = ws_out_tx.clone();
            let ui_p = ui.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    if sp.load(Ordering::Relaxed) {
                        continue;
                    }
                    let last_t = *lus.lock();
                    let should = {
                        let mut p = pe.lock();
                        if p.should_trigger(last_t) {
                            p.mark_triggered();
                            true
                        } else {
                            false
                        }
                    };
                    if should {
                        let mem = memory_manager::load_memory();
                        let mons = background_monitor::list_monitors();
                        let recent: Vec<String> = {
                            let s = sl.lock();
                            s.iter().rev().take(8).rev().cloned().collect()
                        };
                        let prompt = pe.lock().build_prompt(
                            &mem,
                            if mons.is_empty() { None } else { Some(&mons) },
                            if recent.is_empty() { None } else { Some(&recent) },
                        );
                        let _ = tx.send(client_text_msg(&prompt)).await;
                        ui_p.write_log("SYS: Proactive check-in.");
                    }
                }
            })
        };

        let mut out_buf: Vec<String> = Vec::new();
        let mut in_buf: Vec<String> = Vec::new();
        let mut turn_lockin_handled = false;
        let mut dash_cmd_rx = dashboard.take_command_receiver().await;
        let mut phone_audio_rx = dashboard.take_phone_audio_receiver().await;
        let mut tg_cmd_rx = telegram.take_command_receiver().await;

        let mut idle_tick = tokio::time::interval(Duration::from_millis(120));

        // Main session select loop
        loop {
            tokio::select! {
                Some(pcm) = mic_rx.recv() => {
                    if !is_speaking.load(Ordering::Relaxed)
                        && !ui.is_muted()
                        && !last_phone_audio
                            .lock()
                            .map(|t| t.elapsed() < Duration::from_millis(600))
                            .unwrap_or(false)
                    {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&pcm);
                        let _ = ws_out_tx.try_send(json!({
                            "realtimeInput": {
                                "mediaChunks": [{
                                    "mimeType": "audio/pcm;rate=16000",
                                    "data": b64
                                }]
                            }
                        }));
                    }
                }
                Some(pcm) = async {
                    match phone_audio_rx.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => {
                    *last_phone_audio.lock() = Some(Instant::now());
                    if !is_speaking.load(Ordering::Relaxed) && !ui.is_muted() {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&pcm);
                        let _ = ws_out_tx.try_send(json!({
                            "realtimeInput": {
                                "mediaChunks": [{
                                    "mimeType": "audio/pcm;rate=16000",
                                    "data": b64
                                }]
                            }
                        }));
                    }
                }
                Some(text) = ui_text_rx.recv() => {
                    if !text.trim().is_empty() {
                        *last_user_speech.lock() = Instant::now();
                        let outbound = handle_lock_in_intercept(&text, &ui)
                            .unwrap_or_else(|| with_live_time(&text));
                        let _ = ws_out_tx.send(client_text_msg(&outbound)).await;
                    }
                }
                Some(cmd_text) = async {
                    match dash_cmd_rx.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => {
                    if !cmd_text.trim().is_empty() {
                        ui.write_log(&format!("[Web]: {cmd_text}"));
                        *last_user_speech.lock() = Instant::now();
                        let outbound = handle_lock_in_intercept(&cmd_text, &ui)
                            .unwrap_or_else(|| with_live_time(&cmd_text));
                        let _ = ws_out_tx.send(client_text_msg(&outbound)).await;
                    }
                }
                Some(tg_text) = async {
                    match tg_cmd_rx.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => {
                    if !tg_text.trim().is_empty() {
                        ui.write_log(&format!("[Telegram]: {tg_text}"));
                        *last_user_speech.lock() = Instant::now();
                        let outbound = handle_lock_in_intercept(&tg_text, &ui)
                            .unwrap_or_else(|| with_live_time(&tg_text));
                        let _ = ws_out_tx.send(client_text_msg(&outbound)).await;
                    }
                }
                Some(()) = interrupt_rx.recv() => {
                    interrupted.store(true, Ordering::SeqCst);
                    playback.clear();
                    is_speaking.store(false, Ordering::SeqCst);
                    ui.set_speaking(false);
                    ui.set_state(if ui.is_muted() { "MUTED" } else { "LISTENING" });
                    ui.write_log("SYS: Interrupted — listening...");
                }
                _ = idle_tick.tick() => {
                    let playing = playback.is_playing();
                    if is_speaking.load(Ordering::Relaxed) && !playing {
                        is_speaking.store(false, Ordering::Relaxed);
                        ui.set_speaking(false);
                        if !ui.is_muted() {
                            ui.set_state("LISTENING");
                        }
                    }
                }
                ws_item = ws_read.next() => {
                    let Some(msg_res) = ws_item else {
                        break;
                    };
                    let msg = match msg_res {
                        Ok(m) => m,
                        Err(e) => {
                            ui.write_log(&format!("NET: Stream error ({e})"));
                            break;
                        }
                    };
                    let txt = match msg {
                        Message::Text(t) => t.to_string(),
                        Message::Binary(b) => String::from_utf8_lossy(&b).to_string(),
                        Message::Close(f) => {
                            let r = f.map(|c| c.reason.to_string()).unwrap_or_default();
                            if r.contains("API key") {
                                ui.write_log("ERR: API key invalid — please re-enter your key.");
                                ui.request_setup();
                            }
                            break;
                        }
                        _ => continue,
                    };
                    let Ok(val) = serde_json::from_str::<Value>(&txt) else {
                        continue;
                    };

                    if let Some(sc) = val.get("serverContent") {
                        // Incoming 24kHz PCM audio chunks
                        if let Some(parts) = sc
                            .get("modelTurn")
                            .and_then(|m| m.get("parts"))
                            .and_then(|p| p.as_array())
                        {
                            for part in parts {
                                if let Some(b64) = part
                                    .get("inlineData")
                                    .and_then(|d| d.get("data"))
                                    .and_then(|x| x.as_str())
                                {
                                    if !interrupted.load(Ordering::Relaxed) {
                                        if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(b64) {
                                            is_speaking.store(true, Ordering::Relaxed);
                                            ui.set_speaking(true);
                                            ui.set_state("SPEAKING");
                                            playback.push_pcm_i16_le(&raw);
                                        }
                                    }
                                }
                            }
                        }

                        if let Some(t) = sc
                            .get("outputTranscription")
                            .and_then(|x| x.get("text"))
                            .and_then(|x| x.as_str())
                        {
                            let cleaned = clean_transcript(t);
                            if !cleaned.is_empty() && out_buf.last().map(|s| s.as_str()) != Some(&cleaned) {
                                out_buf.push(cleaned);
                            }
                        }

                        if let Some(t) = sc
                            .get("inputTranscription")
                            .and_then(|x| x.get("text"))
                            .and_then(|x| x.as_str())
                        {
                            let cleaned = clean_transcript(t);
                            if !cleaned.is_empty() {
                                in_buf.push(cleaned);
                                *last_user_speech.lock() = Instant::now();
                                if !turn_lockin_handled {
                                    let joined = in_buf.join(" ");
                                    if crate::actions::lock_in_mode::is_enter_lock_in(&joined) {
                                        turn_lockin_handled = true;
                                        ui.set_lock_in_mode(true);
                                        ui.write_log("SYS: LOCK IN MODE ENGAGED — UI set to full red.");
                                    } else if crate::actions::lock_in_mode::is_exit_lock_in(&joined) {
                                        turn_lockin_handled = true;
                                        ui.set_lock_in_mode(false);
                                        ui.write_log("SYS: Lock in mode deactivated — standard UI restored.");
                                    }
                                }
                            }
                        }

                        if sc.get("turnComplete").and_then(|b| b.as_bool()).unwrap_or(false) {
                            turn_lockin_handled = false;
                            turn_done_notify.notify_waiters();
                            if interrupted.swap(false, Ordering::SeqCst) {
                                in_buf.clear();
                                out_buf.clear();
                                continue;
                            }

                            let full_in = in_buf.join(" ").trim().to_string();
                            in_buf.clear();
                            if !full_in.is_empty() {
                                ui.write_log(&format!("You: {full_in}"));
                                if crate::actions::lock_in_mode::is_enter_lock_in(&full_in) && !ui.is_lock_in_mode() {
                                    ui.set_lock_in_mode(true);
                                    ui.write_log("SYS: LOCK IN MODE ENGAGED — UI set to full red.");
                                }
                                session_log.lock().push(format!("User: {full_in}"));
                                dashboard.broadcast(json!({
                                    "type": "log",
                                    "speaker": "user",
                                    "text": full_in,
                                    "ts": Local::now().to_rfc3339(),
                                })).await;
                            }

                            let full_out = out_buf.join(" ").trim().to_string();
                            out_buf.clear();
                            if !full_out.is_empty() {
                                ui.write_log(&format!("{asst_name}: {full_out}"));
                                session_log.lock().push(format!("{asst_name}: {full_out}"));
                                telegram.notify_jarvis_reply(&full_out);
                                dashboard.broadcast(json!({
                                    "type": "log",
                                    "speaker": "jarvis",
                                    "text": full_out,
                                    "ts": Local::now().to_rfc3339(),
                                })).await;
                            }

                            // Pending vision image injection
                            let pv = pending_vision.lock().take();
                            if let Some(v) = pv {
                                let b64 = base64::engine::general_purpose::STANDARD.encode(&v.img_bytes);
                                let _ = ws_out_tx.send(json!({
                                    "clientContent": {
                                        "turns": [{
                                            "role": "user",
                                            "parts": [
                                                { "inlineData": { "mimeType": v.mime_type, "data": b64 } },
                                                { "text": v.question }
                                            ]
                                        }],
                                        "turnComplete": true
                                    }
                                })).await;
                                if vision_cam_active.swap(false, Ordering::SeqCst) {
                                    vision_close_pending.store(true, Ordering::SeqCst);
                                } else {
                                    vision_busy.store(false, Ordering::SeqCst);
                                }
                            } else if vision_close_pending.swap(false, Ordering::SeqCst) {
                                vision_busy.store(false, Ordering::SeqCst);
                                let ui_c = ui.clone();
                                tokio::spawn(async move {
                                    tokio::time::sleep(Duration::from_secs(2)).await;
                                    ui_c.stop_camera_stream();
                                });
                            }
                        }
                    }

                    // Tool calls
                    if let Some(calls) = val
                        .get("toolCall")
                        .and_then(|t| t.get("functionCalls"))
                        .and_then(|f| f.as_array())
                    {
                        let mut responses = Vec::new();
                        for fc in calls {
                            let id = fc.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let name = fc.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));

                            ui.set_state("THINKING");

                            let result_str = if name == "save_memory" {
                                let cat = args.get("category").and_then(|v| v.as_str()).unwrap_or("notes");
                                let k = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
                                let v = args.get("value").and_then(|v| v.as_str()).unwrap_or("");
                                if !k.is_empty() && !v.is_empty() {
                                    memory_manager::update_memory(cat, k, v);
                                }
                                responses.push(json!({
                                    "id": id,
                                    "name": name,
                                    "response": { "result": "ok", "silent": true }
                                }));
                                continue;
                            } else if name == "screen_process" {
                                let now = Instant::now();
                                let elapsed = now.duration_since(*vision_last_time.lock());
                                if vision_busy.load(Ordering::SeqCst) || elapsed < Duration::from_secs(4) {
                                    "Vision is still processing the previous request. I will not call this again.".to_string()
                                } else {
                                    vision_busy.store(true, Ordering::SeqCst);
                                    *vision_last_time.lock() = now;
                                    let angle = args.get("angle").and_then(|v| v.as_str()).unwrap_or("screen").to_lowercase();
                                    let q = args.get("text").and_then(|v| v.as_str()).unwrap_or("What do you see?").to_string();
                                    let cap = if angle == "camera" {
                                        let res = tokio::task::spawn_blocking(capture_camera_jpeg).await.unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
                                        if let Ok(ref bytes) = res {
                                            ui.show_camera_frame(bytes.clone());
                                            vision_cam_active.store(true, Ordering::SeqCst);
                                        }
                                        res
                                    } else {
                                        tokio::task::spawn_blocking(capture_screen_jpeg).await.unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")))
                                    };
                                    match cap {
                                        Ok(bytes) => {
                                            *pending_vision.lock() = Some(PendingVision {
                                                img_bytes: bytes,
                                                mime_type: "image/jpeg".into(),
                                                question: q,
                                                angle: angle.clone(),
                                            });
                                            let stall = if angle == "camera" { "camera" } else { "screen" };
                                            let cap_stall = if angle == "camera" { "Camera" } else { "Screen" };
                                            format!(
                                                "[VISION_ACTIVE] {cap_stall} captured. Immediately say ONE short natural sentence in the user's own language, telling them you are looking at their {stall} right now. Do NOT describe or guess content — the actual image arrives in the NEXT message."
                                            )
                                        }
                                        Err(e) => {
                                            vision_busy.store(false, Ordering::SeqCst);
                                            format!("Could not capture {angle}: {e}")
                                        }
                                    }
                                }
                            } else if name == "close_camera" {
                                ui.stop_camera_stream();
                                "Camera closed.".to_string()
                            } else if name == "shutdown_jarvis" {
                                ui.write_log("SYS: Shutdown requested.");
                                let sl_clone = session_log.clone();
                                let tx_sd = ws_out_tx.clone();
                                tokio::spawn(async move {
                                    save_session_summary_task(sl_clone).await;
                                    let _ = tx_sd.send(client_text_msg("Say a brief natural goodbye to the user.")).await;
                                    tokio::time::sleep(Duration::from_millis(1600)).await;
                                    std::process::exit(0);
                                });
                                "Shutting down.".to_string()
                            } else {
                                let speak_tx = ws_out_tx.clone();
                                let speak_cb: Arc<dyn Fn(String) + Send + Sync> = Arc::new(move |msg: String| {
                                    let _ = speak_tx.try_send(client_text_msg(&msg));
                                });
                                crate::actions::dispatch_tool(&name, &args, &ui, speak_cb).await
                            };

                            if !ui.is_muted() {
                                ui.set_state("LISTENING");
                            }
                            responses.push(json!({
                                "id": id,
                                "name": name,
                                "response": { "result": result_str }
                            }));
                        }
                        if !responses.is_empty() {
                            let _ = ws_out_tx.send(json!({
                                "toolResponse": { "functionResponses": responses }
                            })).await;
                        }
                    }
                }
            }
        }

        // Put dashboard & telegram receivers back for next reconnect
        if let Some(rx) = dash_cmd_rx {
            dashboard.restore_command_receiver(rx).await;
        }
        if let Some(rx) = phone_audio_rx {
            dashboard.restore_phone_audio_receiver(rx).await;
        }
        if let Some(rx) = tg_cmd_rx {
            telegram.restore_command_receiver(rx).await;
        }

        writer_handle.abort();
        sys_task.abort();
        topic_task.abort();
        proactive_task.abort();

        // Save end-of-session summary if >= 3 turns
        let sl_clone = session_log.clone();
        tokio::spawn(async move {
            save_session_summary_task(sl_clone).await;
        });

        is_speaking.store(false, Ordering::SeqCst);
        ui.set_speaking(false);
        ui.set_state("SLEEPING");
        dashboard.broadcast(json!({"type": "status", "state": "sleeping"})).await;
        tokio::time::sleep(Duration::from_secs(conn_backoff)).await;
    }
}

fn with_live_time(text: &str) -> String {
    format!(
        "[LIVE_TIME: {}] {text}",
        Local::now().format("%Y-%m-%d %H:%M:%S")
    )
}

fn handle_lock_in_intercept(text: &str, ui: &UiBridge) -> Option<String> {
    if crate::actions::lock_in_mode::is_enter_lock_in(text) {
        ui.set_lock_in_mode(true);
        ui.write_log("SYS: LOCK IN MODE ENGAGED — UI set to full red.");
        return Some(
            "[LOCK_IN_MODE] Lock in mode is now active and the UI is full red. Respond immediately by saying ONLY the exact words: At your service, sir.".to_string(),
        );
    }
    if crate::actions::lock_in_mode::is_exit_lock_in(text) {
        ui.set_lock_in_mode(false);
        ui.write_log("SYS: Lock in mode deactivated.");
        return Some(
            "[LOCK_IN_MODE_OFF] Lock in mode is now off and the standard UI has been restored. Acknowledge briefly.".to_string(),
        );
    }
    None
}

fn client_text_msg(text: &str) -> Value {
    json!({
        "clientContent": {
            "turns": [{
                "role": "user",
                "parts": [{ "text": text }]
            }],
            "turnComplete": true
        }
    })
}

async fn send_startup_briefing(
    tx: mpsc::Sender<Value>,
    ui: UiBridge,
    turn_done: Arc<Notify>,
) {
    let lang = memory_manager::get_identity_value("language");
    let name = memory_manager::get_identity_value("name");
    let time_str = Local::now().format("%H:%M").to_string();

    let news_handle = tokio::spawn(async {
        web_search::fetch_news_sync("top world news today").await
    });

    tokio::time::sleep(Duration::from_millis(300)).await;

    let lang_clause = if lang.is_empty() {
        String::new()
    } else {
        format!(" Respond in {lang}.")
    };
    let name_clause = if name.is_empty() {
        String::new()
    } else {
        format!(" Address the user as {name}.")
    };

    let session_clause = if let Some(last) = memory_manager::pop_last_session() {
        let when = NaiveDate::parse_from_str(&last.date, "%Y-%m-%d")
            .ok()
            .map(|d| {
                let delta = (Local::now().date_naive() - d).num_days();
                match delta {
                    0 => "earlier today".to_string(),
                    1 => "yesterday".to_string(),
                    n if n > 1 => format!("{n} days ago"),
                    _ => "last time".to_string(),
                }
            })
            .unwrap_or_else(|| "last time".to_string());
        format!(
            " Also briefly and naturally mention that {when}: {}",
            last.summary
        )
    } else {
        String::new()
    };

    let p1 = format!(
        "Greet the user warmly, mention it is {time_str}, and say you are fetching today's news now.{session_clause} Keep it to 2 short sentences max. Do not call any tools.{lang_clause}{name_clause}"
    );
    let _ = tx.send(client_text_msg(&p1)).await;
    ui.write_log("SYS: Briefing phase 1 (greeting) sent.");

    let _ = tokio::time::timeout(Duration::from_secs(6), turn_done.notified()).await;
    tokio::time::sleep(Duration::from_millis(850)).await;

    let news_text = tokio::time::timeout(Duration::from_secs(4), news_handle)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();

    let p2 = if news_text.len() > 60 {
        ui.show_content("NEWS — top world news today", &news_text);
        format!(
            "[BRIEFING] Here are today's top news headlines:\n{news_text}\n\nPick ONE headline, summarise it in one sentence, then say the full list is displayed on screen. Do not call any tools.{lang_clause}"
        )
    } else {
        format!("News headlines could not be fetched right now. Let the user know briefly.{lang_clause}")
    };
    let _ = tx.send(client_text_msg(&p2)).await;
    ui.write_log("SYS: Briefing phase 2 (news) sent.");
}

async fn save_session_summary_task(session_log: Arc<Mutex<Vec<String>>>) {
    let turns: Vec<String> = {
        let mut guard = session_log.lock();
        if guard.len() < 3 {
            return;
        }
        let slice = guard.iter().rev().take(40).rev().cloned().collect();
        guard.clear();
        slice
    };
    let lang = {
        let l = memory_manager::get_identity_value("language");
        if l.is_empty() { "English".into() } else { l }
    };
    let prompt = format!(
        "Summarize this conversation in 1-2 sentences in {lang}. Focus on what the user accomplished or discussed. Output ONLY the summary text, nothing else:\n\n{}",
        turns.join("\n")
    );
    if let Ok(summary) = gemini_rest::generate_text(MODEL_FLASH, &prompt, None).await {
        memory_manager::save_session_summary(&summary, &lang);
    }
}
