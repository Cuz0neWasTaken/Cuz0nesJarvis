//! Native Rust Telegram Bot Remote Controller for J.A.R.V.I.S.
//!
//! Features:
//! - Long-polling (`getUpdates`) over HTTPS (works from anywhere in the world — no port forwarding!)
//! - Strict `chat_id` allowlist with single-use 6-digit `/pair <CODE>` authorization (10-min TTL)
//! - Full AI natural-language control: any text message routes to Gemini Live & replies back to Telegram
//! - Telegram Voice Note transcription via Gemini multimodal (`audio/ogg`) -> executed by JARVIS
//! - Telegram Photo / Document upload -> saved to `%LOCALAPPDATA%\Jarvis\uploads\`, set as active file, & analyzed
//! - Instant built-in slash commands: `/start`, `/help`, `/pair`, `/status`, `/screenshot`, `/camera`,
//!   `/mute`, `/unmute`, `/interrupt`, `/open`, `/volume`, `/lock`, `/logs`, `/say`, `/unpair`
//! - Interactive Telegram Inline Keyboard quick-control buttons (`callback_query`)

use std::collections::HashMap;
use std::fs;
use std::net::UdpSocket;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Local;
use parking_lot::Mutex;
use rand::Rng;
use reqwest::multipart::{Form, Part};
use serde_json::{json, Value};
use tokio::sync::{mpsc, Mutex as AsyncMutex, Notify};

use crate::actions::screen_processor::{capture_camera_jpeg, capture_screen_jpeg};
use crate::core::gemini_rest::{self, MODEL_FLASH};
use crate::core::paths::{configure_hidden, uploads_dir};
use crate::memory::config_manager;
use crate::ui::UiBridge;

const PAIR_TTL_SECS: u64 = 600;
const TELEGRAM_MAX_MSG_LEN: usize = 3950;
const REPLY_WINDOW_SECS: u64 = 120;

#[derive(Debug, Clone)]
pub struct TelegramStatus {
    pub enabled: bool,
    pub has_token: bool,
    pub connected: bool,
    pub bot_username: String,
    pub last_error: String,
    pub allowed_chats: Vec<i64>,
    pub pair_code: Option<String>,
    pub pair_remaining_secs: u64,
}

#[derive(Debug, Clone)]
struct PairingSlot {
    code: String,
    created_at: Instant,
}

#[derive(Debug, Clone)]
struct PendingReplyTarget {
    chat_id: i64,
    requested_at: Instant,
}

struct TelegramState {
    connected: bool,
    bot_username: String,
    last_error: String,
    pair_slot: Option<PairingSlot>,
    last_reply_target: Option<PendingReplyTarget>,
    /// Tracks active chats to avoid duplicate notifications on idle reconnects.
    chat_names: HashMap<i64, String>,
}

#[derive(Clone)]
pub struct TelegramHandle {
    ui: UiBridge,
    state: Arc<Mutex<TelegramState>>,
    cmd_tx: mpsc::UnboundedSender<String>,
    cmd_rx: Arc<AsyncMutex<Option<mpsc::UnboundedReceiver<String>>>>,
    outbound_tx: mpsc::UnboundedSender<(i64, String)>,
    outbound_rx: Arc<AsyncMutex<Option<mpsc::UnboundedReceiver<(i64, String)>>>>,
    reload_notify: Arc<Notify>,
}

impl TelegramHandle {
    pub fn new(ui: UiBridge) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (outbound_tx, outbound_rx) = mpsc::unbounded_channel();
        let cached_user = config_manager::get_telegram_bot_username().unwrap_or_default();
        Self {
            ui,
            state: Arc::new(Mutex::new(TelegramState {
                connected: false,
                bot_username: cached_user,
                last_error: String::new(),
                pair_slot: None,
                last_reply_target: None,
                chat_names: HashMap::new(),
            })),
            cmd_tx,
            cmd_rx: Arc::new(AsyncMutex::new(Some(cmd_rx))),
            outbound_tx,
            outbound_rx: Arc::new(AsyncMutex::new(Some(outbound_rx))),
            reload_notify: Arc::new(Notify::new()),
        }
    }

    pub async fn take_command_receiver(&self) -> Option<mpsc::UnboundedReceiver<String>> {
        self.cmd_rx.lock().await.take()
    }

    pub async fn restore_command_receiver(&self, rx: mpsc::UnboundedReceiver<String>) {
        *self.cmd_rx.lock().await = Some(rx);
    }

    /// Generates a fresh single-use 6-digit pairing code valid for 10 minutes.
    pub fn generate_pair_code(&self) -> String {
        let code = format!("{:06}", rand::thread_rng().gen_range(100_000..=999_999));
        let mut st = self.state.lock();
        st.pair_slot = Some(PairingSlot {
            code: code.clone(),
            created_at: Instant::now(),
        });
        code
    }

    /// Saves token & enabled flag to `%LOCALAPPDATA%\Jarvis\config\api_keys.json`
    /// and immediately wakes the background bot worker to reconnect or pause.
    pub fn configure(&self, token: &str, enabled: bool) {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            config_manager::save_telegram_token(trimmed);
        }
        config_manager::save_telegram_enabled(enabled);
        {
            let mut st = self.state.lock();
            st.last_error.clear();
            if !enabled {
                st.connected = false;
            }
        }
        self.ui.write_log(if enabled {
            "SYS: Telegram Remote settings saved — connecting..."
        } else {
            "SYS: Telegram Remote paused."
        });
        self.reload_notify.notify_waiters();
    }

    pub fn clear_token(&self) {
        config_manager::save_telegram_token("");
        config_manager::save_telegram_enabled(false);
        {
            let mut st = self.state.lock();
            st.connected = false;
            st.bot_username.clear();
            st.last_error.clear();
        }
        self.ui.write_log("SYS: Telegram Bot token removed.");
        self.reload_notify.notify_waiters();
    }

    pub fn revoke_all_chats(&self) {
        config_manager::save_telegram_allowed_chats(&[]);
        self.state.lock().last_reply_target = None;
        self.ui
            .write_log("SYS: Revoked all authorized Telegram chats.");
    }

    pub fn status_snapshot(&self) -> TelegramStatus {
        let st = self.state.lock();
        let (pair_code, pair_rem) = match &st.pair_slot {
            Some(slot) => {
                let elapsed = slot.created_at.elapsed().as_secs();
                if elapsed < PAIR_TTL_SECS {
                    (Some(slot.code.clone()), PAIR_TTL_SECS - elapsed)
                } else {
                    (None, 0)
                }
            }
            None => (None, 0),
        };
        TelegramStatus {
            enabled: config_manager::get_telegram_enabled(),
            has_token: config_manager::get_telegram_token().is_some(),
            connected: st.connected,
            bot_username: st.bot_username.clone(),
            last_error: st.last_error.clone(),
            allowed_chats: config_manager::get_telegram_allowed_chats(),
            pair_code,
            pair_remaining_secs: pair_rem,
        }
    }

    /// Called by `gemini_live.rs` whenever JARVIS finishes a spoken/text turn.
    /// If a Telegram chat issued a recent command, mirrors the reply directly back to Telegram.
    pub fn notify_jarvis_reply(&self, text: &str) {
        let cleaned = text.trim();
        if cleaned.is_empty() {
            return;
        }
        let target_chat = {
            let st = self.state.lock();
            st.last_reply_target.as_ref().and_then(|t| {
                if t.requested_at.elapsed().as_secs() <= REPLY_WINDOW_SECS {
                    Some(t.chat_id)
                } else {
                    None
                }
            })
        };
        if let Some(chat_id) = target_chat {
            let asst = self.ui.assistant_name();
            let _ = self.outbound_tx.send((chat_id, format!("{asst}: {cleaned}")));
        }
    }

    fn verify_and_consume_pair_code(&self, candidate: &str) -> bool {
        let mut st = self.state.lock();
        let ok = st
            .pair_slot
            .as_ref()
            .map(|s| s.created_at.elapsed().as_secs() < PAIR_TTL_SECS && s.code == candidate.trim())
            .unwrap_or(false);
        if ok {
            st.pair_slot = None;
        }
        ok
    }

    fn mark_reply_target(&self, chat_id: i64) {
        self.state.lock().last_reply_target = Some(PendingReplyTarget {
            chat_id,
            requested_at: Instant::now(),
        });
    }

    /// Background Tokio worker: manages Bot API connection, long-polling, and outbound reply delivery.
    pub async fn serve(self) {
        let client = match reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(38))
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                self.state.lock().last_error = format!("HTTP client error: {e}");
                return;
            }
        };

        // Dedicated outbound reply sender task (reads latest configured token)
        if let Some(mut out_rx) = self.outbound_rx.lock().await.take() {
            let c_out = client.clone();
            tokio::spawn(async move {
                while let Some((chat_id, msg)) = out_rx.recv().await {
                    if !config_manager::get_telegram_enabled() {
                        continue;
                    }
                    if let Some(tok) = config_manager::get_telegram_token() {
                        let _ = send_text_chunked(&c_out, &tok, chat_id, &msg, None).await;
                    }
                }
            });
        }

        let mut offset: i64 = 0;
        let mut backoff_secs: u64 = 2;

        loop {
            let enabled = config_manager::get_telegram_enabled();
            let token_opt = config_manager::get_telegram_token();

            if !enabled || token_opt.is_none() {
                self.state.lock().connected = false;
                self.reload_notify.notified().await;
                backoff_secs = 2;
                continue;
            }

            let token = token_opt.unwrap();

            // Verify token via getMe before entering polling loop
            match tg_get_me(&client, &token).await {
                Ok(username) => {
                    backoff_secs = 2;
                    let was_connected = {
                        let mut st = self.state.lock();
                        let prev = st.connected;
                        st.connected = true;
                        st.bot_username = username.clone();
                        st.last_error.clear();
                        prev
                    };
                    config_manager::save_telegram_bot_username(&username);
                    if !was_connected {
                        self.ui.write_log(&format!(
                            "SYS: Telegram Remote connected as @{username}"
                        ));
                        let _ = tg_set_my_commands(&client, &token).await;
                    }
                }
                Err(e) => {
                    let msg = format!("{e}").replace(&token, "<BOT_TOKEN>");
                    {
                        let mut st = self.state.lock();
                        st.connected = false;
                        st.last_error = msg.clone();
                    }
                    self.ui
                        .write_log(&format!("NET: Telegram connect failed ({msg})"));
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                        _ = self.reload_notify.notified() => { backoff_secs = 2; }
                    }
                    backoff_secs = (backoff_secs * 2).min(30);
                    continue;
                }
            }

            // Inner long-polling loop for this token
            loop {
                if !config_manager::get_telegram_enabled()
                    || config_manager::get_telegram_token().as_deref() != Some(token.as_str())
                {
                    self.state.lock().connected = false;
                    break;
                }

                let poll_fut = tg_get_updates(&client, &token, offset);
                let updates_res = tokio::select! {
                    r = poll_fut => Some(r),
                    _ = self.reload_notify.notified() => None,
                };

                let Some(res) = updates_res else {
                    break;
                };

                match res {
                    Ok(updates) => {
                        backoff_secs = 2;
                        for upd in updates {
                            if let Some(uid) = upd.get("update_id").and_then(|v| v.as_i64()) {
                                offset = offset.max(uid + 1);
                            }
                            let this = self.clone();
                            let c = client.clone();
                            let tok = token.clone();
                            tokio::spawn(async move {
                                this.handle_update(&c, &tok, upd).await;
                            });
                        }
                    }
                    Err(e) => {
                        let emsg = format!("{e}").replace(&token, "<BOT_TOKEN>");
                        self.state.lock().last_error = emsg.clone();
                        if emsg.contains("401") || emsg.contains("409") {
                            self.state.lock().connected = false;
                            self.ui
                                .write_log(&format!("ERR: Telegram polling error ({emsg})"));
                            tokio::select! {
                                _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                                _ = self.reload_notify.notified() => {}
                            }
                            backoff_secs = (backoff_secs * 2).min(30);
                            break;
                        }
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                            _ = self.reload_notify.notified() => { break; }
                        }
                        backoff_secs = (backoff_secs * 2).min(20);
                    }
                }
            }
        }
    }

    async fn handle_update(&self, client: &reqwest::Client, token: &str, upd: Value) {
        // 1. Inline keyboard button callbacks
        if let Some(cb) = upd.get("callback_query") {
            let cb_id = cb.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let data = cb.get("data").and_then(|v| v.as_str()).unwrap_or("");
            let chat_id = cb
                .get("message")
                .and_then(|m| m.get("chat"))
                .and_then(|c| c.get("id"))
                .and_then(|i| i.as_i64());

            let _ = tg_answer_callback(client, token, cb_id).await;
            if let Some(cid) = chat_id {
                if !is_chat_authorized(cid) {
                    let _ = send_text_chunked(
                        client,
                        token,
                        cid,
                        "Unauthorized chat. Open JARVIS -> Controls -> Telegram Remote and send /pair <CODE>.",
                        None,
                    )
                    .await;
                    return;
                }
                self.dispatch_command(client, token, cid, data).await;
            }
            return;
        }

        // 2. Standard messages (text, voice, photo, document)
        let Some(msg) = upd.get("message") else {
            return;
        };
        let Some(chat_id) = msg
            .get("chat")
            .and_then(|c| c.get("id"))
            .and_then(|i| i.as_i64())
        else {
            return;
        };

        let sender_name = msg
            .get("from")
            .and_then(|f| {
                f.get("first_name")
                    .and_then(|s| s.as_str())
                    .or_else(|| f.get("username").and_then(|s| s.as_str()))
            })
            .unwrap_or("Telegram")
            .to_string();
        self.state
            .lock()
            .chat_names
            .insert(chat_id, sender_name.clone());

        // Handle text messages (including /pair for unauthorized chats!)
        if let Some(text) = msg.get("text").and_then(|t| t.as_str()) {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return;
            }

            if let Some(code) = parse_pair_command(trimmed) {
                if self.verify_and_consume_pair_code(code) {
                    config_manager::add_telegram_allowed_chat(chat_id);
                    self.ui.write_log(&format!(
                        "SYS: Telegram paired with {sender_name} (chat {chat_id})."
                    ));
                    let asst = self.ui.assistant_name();
                    let welcome = format!(
                        "{asst} paired successfully!\n\nYou can now send ANY natural language command, voice note, photo, or document directly here, or tap a quick action below."
                    );
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        &welcome,
                        Some(quick_control_keyboard()),
                    )
                    .await;
                } else {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Invalid or expired pairing code. Open JARVIS -> Gear -> Telegram Remote to generate a new 6-digit code.",
                        None,
                    )
                    .await;
                }
                return;
            }

            if !is_chat_authorized(chat_id) {
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    "This JARVIS PC is locked to authorized Telegram chats.\n\nTo connect:\n1. Open JARVIS on your PC\n2. Click Gear -> TELEGRAM REMOTE\n3. Send /pair <6-DIGIT-CODE> here.",
                    None,
                )
                .await;
                return;
            }

            self.dispatch_command(client, token, chat_id, trimmed).await;
            return;
        }

        // Everything below requires an already-authorized chat
        if !is_chat_authorized(chat_id) {
            return;
        }

        // Handle Telegram Voice Note (.ogg) -> transcribe with Gemini -> route to JARVIS!
        if let Some(voice) = msg.get("voice") {
            if let Some(file_id) = voice.get("file_id").and_then(|v| v.as_str()) {
                let _ = tg_send_chat_action(client, token, chat_id, "typing").await;
                match tg_download_file(client, token, file_id).await {
                    Ok((bytes, _fname)) => {
                        match gemini_rest::generate_multimodal(
                            MODEL_FLASH,
                            "Transcribe this short voice command accurately in its original language. Output ONLY the exact spoken words, nothing else.",
                            "audio/ogg",
                            &bytes,
                        )
                        .await
                        {
                            Ok(transcript) if !transcript.trim().is_empty() => {
                                let t = transcript.trim().to_string();
                                let _ = send_text_chunked(
                                    client,
                                    token,
                                    chat_id,
                                    &format!("Heard: \"{t}\""),
                                    None,
                                )
                                .await;
                                self.forward_to_jarvis(chat_id, &t);
                            }
                            Ok(_) => {
                                let _ = send_text_chunked(
                                    client,
                                    token,
                                    chat_id,
                                    "Could not catch any speech in that voice note.",
                                    None,
                                )
                                .await;
                            }
                            Err(e) => {
                                let _ = send_text_chunked(
                                    client,
                                    token,
                                    chat_id,
                                    &format!("Voice transcription failed: {e}"),
                                    None,
                                )
                                .await;
                            }
                        }
                    }
                    Err(e) => {
                        let _ = send_text_chunked(
                            client,
                            token,
                            chat_id,
                            &format!("Failed to download voice note: {e}"),
                            None,
                        )
                        .await;
                    }
                }
            }
            return;
        }

        // Handle Telegram Photo or Document upload -> save to uploads/ + pass to JARVIS
        let caption = msg
            .get("caption")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let media_id_and_name: Option<(String, String)> = if let Some(doc) = msg.get("document") {
            doc.get("file_id").and_then(|v| v.as_str()).map(|fid| {
                let fname = doc
                    .get("file_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("telegram_file")
                    .to_string();
                (fid.to_string(), fname)
            })
        } else if let Some(photos) = msg.get("photo").and_then(|v| v.as_array()) {
            photos
                .last()
                .and_then(|largest| largest.get("file_id"))
                .and_then(|v| v.as_str())
                .map(|fid| (fid.to_string(), "telegram_photo.jpg".to_string()))
        } else {
            None
        };

        if let Some((file_id, fallback_name)) = media_id_and_name {
            let _ = tg_send_chat_action(client, token, chat_id, "typing").await;
            match tg_download_file(client, token, &file_id).await {
                Ok((bytes, remote_name)) => {
                    let safe_name = sanitize_filename(if fallback_name != "telegram_file" {
                        &fallback_name
                    } else {
                        &remote_name
                    });
                    let dir = uploads_dir();
                    let _ = fs::create_dir_all(&dir);
                    let dest = dir.join(format!(
                        "{}_{}",
                        chrono::Local::now().format("%Y%m%d_%H%M%S"),
                        safe_name
                    ));
                    if fs::write(&dest, &bytes).is_ok() {
                        let path_str = dest.display().to_string();
                        self.ui.set_current_file(Some(path_str.clone()));
                        self.ui
                            .write_log(&format!("[Telegram]: Uploaded {safe_name}"));
                        let prompt = if caption.is_empty() {
                            format!(
                                "I just uploaded '{safe_name}' from Telegram (saved at {path_str}). Analyze it using file_processor and tell me what's in it."
                            )
                        } else {
                            format!(
                                "I uploaded '{safe_name}' from Telegram (saved at {path_str}). {caption}"
                            )
                        };
                        self.forward_to_jarvis(chat_id, &prompt);
                    }
                }
                Err(e) => {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        &format!("Could not download attachment: {e}"),
                        None,
                    )
                    .await;
                }
            }
        }
    }

    async fn dispatch_command(
        &self,
        client: &reqwest::Client,
        token: &str,
        chat_id: i64,
        raw: &str,
    ) {
        let parsed = parse_slash_command(raw);
        match parsed {
            ParsedCommand::Help => {
                let asst = self.ui.assistant_name();
                let help = format!(
                    "{asst} — Telegram Remote Control\n\n\
                    Send ANY normal message, voice note, photo, or file to control your PC with {asst}'s AI tools.\n\n\
                    Info & Utilities:\n\
                    /time — Current time, date & PC uptime\n\
                    /status — Live CPU, RAM, GPU, Temp & Net\n\
                    /weather <city> — Live weather forecast\n\
                    /news [topic] — Latest news headlines\n\
                    /search <query> — Web search answer\n\
                    /ip — Local IP & Web Dashboard link\n\
                    /clipboard [text] — Read or set PC clipboard\n\
                    /remind <HH:MM> <msg> — Set a timed reminder\n\
                    /files [desktop|downloads|path] — List files\n\
                    /games — List installed Steam & Epic games\n\
                    /logs — Recent JARVIS Activity Log\n\n\
                    Screen, Audio & Apps:\n\
                    /screenshot — Capture desktop screenshot\n\
                    /camera — Capture webcam snapshot\n\
                    /volume <0-100> — Set PC volume\n\
                    /volup | /voldown | /muteaudio — Quick audio\n\
                    /playpause — Play / Pause media\n\
                    /brightness <up|down> — Adjust screen brightness\n\
                    /darkmode — Toggle Windows dark mode\n\
                    /wifi — Toggle Wi-Fi on/off\n\
                    /open <app> | /close [app] — Launch or close app\n\
                    /desktop — Show desktop (Win+D)\n\
                    /url <link> | /youtube <query> — Open web / YouTube\n\
                    /type <text> | /press <keys> — Type or press hotkey\n\n\
                    JARVIS & Power Control:\n\
                    /mute | /unmute | /interrupt — Mic & speech\n\
                    /lock | /screenoff — Lock PC or turn off display\n\
                    /sleep | /restart | /shutdown — Power controls (with confirm)\n\
                    /cancelshutdown — Cancel a scheduled shutdown/restart\n\
                    /quitjarvis — Exit {asst} on your PC\n\
                    /unpair — Disconnect this Telegram chat"
                );
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    &help,
                    Some(quick_control_keyboard()),
                )
                .await;
            }
            ParsedCommand::Time => {
                let now = Local::now();
                let m = self.ui.metrics();
                let body = format!(
                    "Local Time: {}\nDate: {}\nTimezone: UTC{}\nPC Uptime: {}",
                    now.format("%H:%M:%S"),
                    now.format("%A, %d %B %Y"),
                    now.format("%:z"),
                    m.uptime
                );
                let _ = send_text_chunked(client, token, chat_id, &body, None).await;
            }
            ParsedCommand::Weather(city) => {
                if city.is_empty() {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage: /weather <city> (e.g. /weather London)",
                        None,
                    )
                    .await;
                    return;
                }
                let _ = tg_send_chat_action(client, token, chat_id, "typing").await;
                self.ui.write_log(&format!("[Telegram]: /weather {city}"));
                let prompt = format!(
                    "What is the current weather and today's forecast in {city}? Give temperature (°C and °F), condition, wind, and rain chance in 3 concise lines."
                );
                let res = match gemini_rest::generate_grounded_search(&prompt).await {
                    Ok(ans) => ans,
                    Err(e) => format!("Weather lookup failed: {e}"),
                };
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Search(query) => {
                if query.is_empty() {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage: /search <query> (e.g. /search latest Rust release)",
                        None,
                    )
                    .await;
                    return;
                }
                let _ = tg_send_chat_action(client, token, chat_id, "typing").await;
                self.ui.write_log(&format!("[Telegram]: /search {query}"));
                let res = crate::actions::web_search::run(
                    &json!({ "query": query, "mode": "search" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::News(topic) => {
                let _ = tg_send_chat_action(client, token, chat_id, "typing").await;
                let q = if topic.is_empty() {
                    "top world news today".to_string()
                } else {
                    topic
                };
                self.ui.write_log(&format!("[Telegram]: /news {q}"));
                let res = crate::actions::web_search::fetch_news_sync(&q).await;
                let body = if res.trim().is_empty() {
                    "Could not fetch news right now.".to_string()
                } else {
                    format!("Headlines — {q}:\n\n{res}")
                };
                let _ = send_text_chunked(client, token, chat_id, &body, None).await;
            }
            ParsedCommand::Ip => {
                let ip = local_lan_ip();
                let body = format!(
                    "PC Network Info\nLocal LAN IP: {ip}\nWeb Dashboard: http://{ip}:8000"
                );
                let _ = send_text_chunked(client, token, chat_id, &body, None).await;
            }
            ParsedCommand::Clipboard(arg) => {
                if arg.is_empty() {
                    let res = tokio::task::spawn_blocking(|| {
                        arboard::Clipboard::new()
                            .and_then(|mut cb| cb.get_text())
                            .map(|t| {
                                if t.trim().is_empty() {
                                    "Clipboard is empty.".to_string()
                                } else {
                                    format!("PC Clipboard:\n\n{t}")
                                }
                            })
                            .unwrap_or_else(|e| format!("Could not read clipboard: {e}"))
                    })
                    .await
                    .unwrap_or_else(|e| format!("Clipboard error: {e}"));
                    let _ = send_text_chunked(client, token, chat_id, &res, None).await;
                } else {
                    let txt = arg.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        arboard::Clipboard::new()
                            .and_then(|mut cb| cb.set_text(txt))
                            .map(|_| "PC clipboard updated.".to_string())
                            .unwrap_or_else(|e| format!("Could not set clipboard: {e}"))
                    })
                    .await
                    .unwrap_or_else(|e| format!("Clipboard error: {e}"));
                    self.ui.write_log("[Telegram]: Updated PC clipboard.");
                    let _ = send_text_chunked(client, token, chat_id, &res, None).await;
                }
            }
            ParsedCommand::Remind(arg) => {
                if let Some((date_s, time_s, msg_s)) = parse_remind_args(&arg) {
                    self.ui
                        .write_log(&format!("[Telegram]: /remind {date_s} {time_s} {msg_s}"));
                    let ui_c = self.ui.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        crate::actions::reminder::run(
                            &json!({
                                "date": date_s,
                                "time": time_s,
                                "message": msg_s
                            }),
                            &ui_c,
                        )
                    })
                    .await
                    .unwrap_or_else(|e| format!("Reminder error: {e}"));
                    let _ = send_text_chunked(client, token, chat_id, &res, None).await;
                } else {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage:\n/remind HH:MM <message>\n/remind YYYY-MM-DD HH:MM <message>\nExample: /remind 18:30 Call Alex",
                        None,
                    )
                    .await;
                }
            }
            ParsedCommand::Shutdown(confirm) => {
                if confirm {
                    self.ui.write_log("[Telegram]: Confirmed PC SHUTDOWN (10s).");
                    let res = crate::actions::computer_settings::run(
                        &json!({ "action": "shutdown", "confirmed": "yes" }),
                        &self.ui,
                    )
                    .await;
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        &format!("{res}\nPC shutting down in 10 seconds. Send /cancelshutdown to abort!"),
                        Some(json!({
                            "inline_keyboard": [[
                                { "text": "Cancel Shutdown", "callback_data": "/cancelshutdown" }
                            ]]
                        })),
                    )
                    .await;
                } else {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Confirm PC SHUTDOWN?\nThis will turn off your computer in 10 seconds.",
                        Some(confirm_keyboard("Confirm Shutdown", "/shutdown confirm")),
                    )
                    .await;
                }
            }
            ParsedCommand::Restart(confirm) => {
                if confirm {
                    self.ui.write_log("[Telegram]: Confirmed PC RESTART (10s).");
                    let res = crate::actions::computer_settings::run(
                        &json!({ "action": "restart", "confirmed": "yes" }),
                        &self.ui,
                    )
                    .await;
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        &format!("{res}\nPC restarting in 10 seconds. Send /cancelshutdown to abort!"),
                        Some(json!({
                            "inline_keyboard": [[
                                { "text": "Cancel Restart", "callback_data": "/cancelshutdown" }
                            ]]
                        })),
                    )
                    .await;
                } else {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Confirm PC RESTART?\nThis will reboot your computer in 10 seconds.",
                        Some(confirm_keyboard("Confirm Restart", "/restart confirm")),
                    )
                    .await;
                }
            }
            ParsedCommand::CancelShutdown => {
                self.ui.write_log("[Telegram]: Cancelled pending shutdown/restart.");
                let ok = tokio::task::spawn_blocking(|| {
                    let mut cmd = Command::new("shutdown");
                    configure_hidden(&mut cmd);
                    cmd.arg("/a").status().map(|s| s.success()).unwrap_or(false)
                })
                .await
                .unwrap_or(false);
                let msg = if ok {
                    "Scheduled shutdown/restart cancelled."
                } else {
                    "No scheduled shutdown/restart was active."
                };
                let _ = send_text_chunked(client, token, chat_id, msg, None).await;
            }
            ParsedCommand::Sleep(confirm) => {
                if confirm {
                    self.ui.write_log("[Telegram]: Putting PC to sleep.");
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Putting PC to sleep now...",
                        None,
                    )
                    .await;
                    let _ = tokio::task::spawn_blocking(|| {
                        let mut cmd = Command::new("rundll32.exe");
                        configure_hidden(&mut cmd);
                        let _ = cmd.args(["powrprof.dll,SetSuspendState", "0,1,0"]).spawn();
                    })
                    .await;
                } else {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Confirm putting PC to SLEEP?",
                        Some(confirm_keyboard("Confirm Sleep", "/sleep confirm")),
                    )
                    .await;
                }
            }
            ParsedCommand::ScreenOff => {
                self.ui.write_log("[Telegram]: Turning off display.");
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "sleep_display" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::QuitJarvis(confirm) => {
                if confirm {
                    self.ui.write_log("[Telegram]: Exiting JARVIS.");
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Shutting down J.A.R.V.I.S on your PC. Goodbye!",
                        None,
                    )
                    .await;
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    std::process::exit(0);
                } else {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Confirm closing J.A.R.V.I.S on your PC? (Telegram control stops until JARVIS is launched again.)",
                        Some(confirm_keyboard("Confirm Quit JARVIS", "/quitjarvis confirm")),
                    )
                    .await;
                }
            }
            ParsedCommand::CancelAction => {
                let _ = send_text_chunked(client, token, chat_id, "Action cancelled.", None).await;
            }
            ParsedCommand::VolUp => {
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "volume_up" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::VolDown => {
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "volume_down" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::MuteAudio => {
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "toggle_mute" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::PlayPause => {
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "play_pause" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Brightness(dir) => {
                let act = match dir.trim().to_lowercase().as_str() {
                    "up" | "+" | "high" | "increase" => "brightness_up",
                    "down" | "-" | "low" | "decrease" => "brightness_down",
                    _ => {
                        let _ = send_text_chunked(
                            client,
                            token,
                            chat_id,
                            "Usage: /brightness up  or  /brightness down",
                            None,
                        )
                        .await;
                        return;
                    }
                };
                let res =
                    crate::actions::computer_settings::run(&json!({ "action": act }), &self.ui)
                        .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::DarkMode => {
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "dark_mode" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Wifi => {
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "toggle_wifi" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Desktop => {
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "show_desktop" }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::CloseApp(app) => {
                if app.is_empty() {
                    self.ui.write_log("[Telegram]: Closing active window.");
                    let res = crate::actions::computer_settings::run(
                        &json!({ "action": "close_app" }),
                        &self.ui,
                    )
                    .await;
                    let _ = send_text_chunked(client, token, chat_id, &res, None).await;
                } else {
                    self.ui.write_log(&format!("[Telegram]: Closing {app}"));
                    let target = if app.to_lowercase().ends_with(".exe") {
                        app.clone()
                    } else {
                        format!("{app}.exe")
                    };
                    let res = tokio::task::spawn_blocking(move || {
                        let mut cmd = Command::new("taskkill");
                        configure_hidden(&mut cmd);
                        match cmd.args(["/IM", &target, "/F"]).output() {
                            Ok(o) if o.status.success() => format!("Closed {target}."),
                            Ok(o) => {
                                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                                if err.is_empty() {
                                    format!("Could not close {target} (not running?).")
                                } else {
                                    format!("Could not close {target}: {err}")
                                }
                            }
                            Err(e) => format!("Failed to close {target}: {e}"),
                        }
                    })
                    .await
                    .unwrap_or_else(|e| format!("Close app error: {e}"));
                    let _ = send_text_chunked(client, token, chat_id, &res, None).await;
                }
            }
            ParsedCommand::TypeText(txt) => {
                if txt.is_empty() {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage: /type <text to type on PC>",
                        None,
                    )
                    .await;
                    return;
                }
                self.ui.write_log("[Telegram]: Typing text on PC.");
                let res = crate::actions::computer_settings::run(
                    &json!({ "action": "type_text", "value": txt }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::PressKey(keys) => {
                if keys.is_empty() {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage: /press <key or combo> (e.g. /press enter, /press ctrl+s)",
                        None,
                    )
                    .await;
                    return;
                }
                self.ui.write_log(&format!("[Telegram]: /press {keys}"));
                let act = if keys.contains('+') {
                    json!({ "action": "hotkey", "keys": keys })
                } else {
                    json!({ "action": "press", "key": keys })
                };
                let res = crate::actions::computer_control::run(&act, &self.ui).await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::OpenUrl(link) => {
                if link.is_empty() {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage: /url <website> (e.g. /url github.com)",
                        None,
                    )
                    .await;
                    return;
                }
                let full_url = if link.starts_with("http://") || link.starts_with("https://") {
                    link
                } else {
                    format!("https://{link}")
                };
                self.ui.write_log(&format!("[Telegram]: /url {full_url}"));
                let msg = match open::that(&full_url) {
                    Ok(()) => format!("Opened {full_url} on your PC."),
                    Err(e) => format!("Could not open URL: {e}"),
                };
                let _ = send_text_chunked(client, token, chat_id, &msg, None).await;
            }
            ParsedCommand::YouTube(query) => {
                if query.is_empty() {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage: /youtube <search query> (e.g. /youtube lofi hip hop)",
                        None,
                    )
                    .await;
                    return;
                }
                self.ui.write_log(&format!("[Telegram]: /youtube {query}"));
                let res = crate::actions::youtube_video::run(
                    &json!({ "action": "play", "query": query }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Files(path_arg) => {
                let target = if path_arg.is_empty() {
                    "desktop".to_string()
                } else {
                    path_arg
                };
                self.ui.write_log(&format!("[Telegram]: /files {target}"));
                let ui_c = self.ui.clone();
                let res = tokio::task::spawn_blocking(move || {
                    crate::actions::file_controller::run(
                        &json!({ "action": "list", "path": target }),
                        &ui_c,
                    )
                })
                .await
                .unwrap_or_else(|e| format!("File list error: {e}"));
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Games => {
                let _ = tg_send_chat_action(client, token, chat_id, "typing").await;
                self.ui.write_log("[Telegram]: /games");
                let speak: Arc<dyn Fn(String) + Send + Sync> = Arc::new(|_| {});
                let res = crate::actions::game_updater::run(
                    &json!({ "action": "list", "platform": "both" }),
                    &self.ui,
                    speak,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Status => {
                let m = self.ui.metrics();
                let gpu = if m.gpu_percent >= 0.0 {
                    format!("{:.0}%", m.gpu_percent)
                } else {
                    "N/A".into()
                };
                let tmp = if m.cpu_temp_c >= 0.0 {
                    format!("{:.0}°C", m.cpu_temp_c)
                } else {
                    "N/A".into()
                };
                let mic = if self.ui.is_muted() {
                    "MUTED"
                } else {
                    "ACTIVE"
                };
                let body = format!(
                    "J.A.R.V.I.S System Status\n\
                    State: {}\n\
                    Mic: {mic}\n\
                    CPU: {:.0}%  |  RAM: {:.0}%\n\
                    GPU: {gpu}  |  Temp: {tmp}\n\
                    Net: {:.1} MB/s\n\
                    Uptime: {}  |  Processes: {}",
                    self.ui.state(),
                    m.cpu_percent,
                    m.mem_percent,
                    m.net_mb_s,
                    m.uptime,
                    m.process_count,
                );
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    &body,
                    Some(quick_control_keyboard()),
                )
                .await;
            }
            ParsedCommand::Screenshot => {
                let _ = tg_send_chat_action(client, token, chat_id, "upload_photo").await;
                self.ui
                    .write_log("[Telegram]: Requested desktop screenshot.");
                match tokio::task::spawn_blocking(capture_screen_jpeg).await {
                    Ok(Ok(bytes)) => {
                        if let Err(e) =
                            tg_send_photo(client, token, chat_id, bytes, "Desktop Screenshot").await
                        {
                            let _ = send_text_chunked(
                                client,
                                token,
                                chat_id,
                                &format!("Failed sending screenshot: {e}"),
                                None,
                            )
                            .await;
                        }
                    }
                    Ok(Err(e)) => {
                        let _ = send_text_chunked(
                            client,
                            token,
                            chat_id,
                            &format!("Screenshot failed: {e}"),
                            None,
                        )
                        .await;
                    }
                    Err(e) => {
                        let _ = send_text_chunked(
                            client,
                            token,
                            chat_id,
                            &format!("Screenshot worker error: {e}"),
                            None,
                        )
                        .await;
                    }
                }
            }
            ParsedCommand::Camera => {
                let _ = tg_send_chat_action(client, token, chat_id, "upload_photo").await;
                self.ui.write_log("[Telegram]: Requested camera snapshot.");
                match tokio::task::spawn_blocking(capture_camera_jpeg).await {
                    Ok(Ok(bytes)) => {
                        if let Err(e) =
                            tg_send_photo(client, token, chat_id, bytes, "Webcam Snapshot").await
                        {
                            let _ = send_text_chunked(
                                client,
                                token,
                                chat_id,
                                &format!("Failed sending camera photo: {e}"),
                                None,
                            )
                            .await;
                        }
                    }
                    Ok(Err(e)) => {
                        let _ = send_text_chunked(
                            client,
                            token,
                            chat_id,
                            &format!("Camera capture failed: {e}"),
                            None,
                        )
                        .await;
                    }
                    Err(e) => {
                        let _ = send_text_chunked(
                            client,
                            token,
                            chat_id,
                            &format!("Camera worker error: {e}"),
                            None,
                        )
                        .await;
                    }
                }
            }
            ParsedCommand::Mute => {
                self.ui.set_muted(true);
                self.ui.write_log("[Telegram]: Microphone muted.");
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    "Microphone is now MUTED.",
                    Some(quick_control_keyboard()),
                )
                .await;
            }
            ParsedCommand::Unmute => {
                self.ui.set_muted(false);
                self.ui.write_log("[Telegram]: Microphone unmuted.");
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    "Microphone is now ACTIVE.",
                    Some(quick_control_keyboard()),
                )
                .await;
            }
            ParsedCommand::ToggleMute => {
                let next = !self.ui.is_muted();
                self.ui.set_muted(next);
                let txt = if next {
                    "Microphone is now MUTED."
                } else {
                    "Microphone is now ACTIVE."
                };
                self.ui.write_log(&format!("[Telegram]: {txt}"));
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    txt,
                    Some(quick_control_keyboard()),
                )
                .await;
            }
            ParsedCommand::Interrupt => {
                self.ui.trigger_interrupt();
                self.ui.write_log("[Telegram]: Interrupted speech.");
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    "Interrupted JARVIS speech.",
                    None,
                )
                .await;
            }
            ParsedCommand::OpenApp(app) => {
                if app.is_empty() {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage: /open <application name> (e.g. /open spotify)",
                        None,
                    )
                    .await;
                    return;
                }
                self.ui.write_log(&format!("[Telegram]: /open {app}"));
                let res = crate::actions::open_app::run(&json!({ "app_name": app }), &self.ui);
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Volume(arg) => {
                if arg.is_empty() {
                    let _ = send_text_chunked(
                        client,
                        token,
                        chat_id,
                        "Usage: /volume <0-100> (e.g. /volume 40)",
                        None,
                    )
                    .await;
                    return;
                }
                self.ui.write_log(&format!("[Telegram]: /volume {arg}"));
                let res = crate::actions::computer_settings::run(
                    &json!({
                        "action": "volume_set",
                        "value": arg
                    }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Lock => {
                self.ui.write_log("[Telegram]: Locking PC.");
                let res = crate::actions::computer_settings::run(
                    &json!({
                        "action": "lock_screen"
                    }),
                    &self.ui,
                )
                .await;
                let _ = send_text_chunked(client, token, chat_id, &res, None).await;
            }
            ParsedCommand::Logs => {
                let logs = self.ui.logs_snapshot();
                let tail: Vec<String> = logs.into_iter().rev().take(15).rev().collect();
                let body = if tail.is_empty() {
                    "Activity log is empty.".to_string()
                } else {
                    format!("Recent Activity Log:\n\n{}", tail.join("\n"))
                };
                let _ = send_text_chunked(client, token, chat_id, &body, None).await;
            }
            ParsedCommand::LockIn => {
                self.ui.set_lock_in_mode(true);
                self.ui
                    .write_log("[Telegram]: LOCK IN MODE ENGAGED — UI set to full red.");
                let _ = send_text_chunked(client, token, chat_id, "At your service, sir.", None)
                    .await;
            }
            ParsedCommand::UnlockIn => {
                self.ui.set_lock_in_mode(false);
                self.ui
                    .write_log("[Telegram]: Lock in mode deactivated — standard UI restored.");
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    "Lock in mode deactivated. Standard UI restored.",
                    None,
                )
                .await;
            }
            ParsedCommand::Unpair => {
                config_manager::remove_telegram_allowed_chat(chat_id);
                self.ui
                    .write_log(&format!("[Telegram]: Chat {chat_id} unpaired."));
                let _ = send_text_chunked(
                    client,
                    token,
                    chat_id,
                    "This chat has been unpaired from JARVIS.",
                    None,
                )
                .await;
            }
            ParsedCommand::NaturalLanguage(prompt) => {
                let _ = tg_send_chat_action(client, token, chat_id, "typing").await;
                self.forward_to_jarvis(chat_id, &prompt);
            }
        }
    }

    fn forward_to_jarvis(&self, chat_id: i64, prompt: &str) {
        self.mark_reply_target(chat_id);
        let _ = self.cmd_tx.send(prompt.to_string());
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParsedCommand {
    Help,
    Time,
    Status,
    Weather(String),
    Search(String),
    News(String),
    Ip,
    Clipboard(String),
    Remind(String),
    Screenshot,
    Camera,
    Mute,
    Unmute,
    ToggleMute,
    Interrupt,
    OpenApp(String),
    CloseApp(String),
    Desktop,
    TypeText(String),
    PressKey(String),
    OpenUrl(String),
    YouTube(String),
    Files(String),
    Games,
    Volume(String),
    VolUp,
    VolDown,
    MuteAudio,
    PlayPause,
    Brightness(String),
    DarkMode,
    Wifi,
    Lock,
    ScreenOff,
    Sleep(bool),
    Restart(bool),
    Shutdown(bool),
    CancelShutdown,
    QuitJarvis(bool),
    CancelAction,
    Logs,
    LockIn,
    UnlockIn,
    Unpair,
    NaturalLanguage(String),
}

pub fn parse_pair_command(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    let mut parts = trimmed.split_whitespace();
    let cmd = parts.next()?;
    let base = cmd.split('@').next().unwrap_or(cmd).to_lowercase();
    if base == "/pair" {
        let code = parts.next()?;
        if !code.is_empty() {
            return Some(code);
        }
    }
    None
}

fn is_confirm_arg(rest: &str) -> bool {
    matches!(
        rest.trim().to_lowercase().as_str(),
        "confirm" | "yes" | "y" | "now" | "force"
    )
}

pub fn parse_remind_args(arg: &str) -> Option<(String, String, String)> {
    let tokens: Vec<&str> = arg.split_whitespace().collect();
    if tokens.len() < 2 {
        return None;
    }
    // Format A: YYYY-MM-DD HH:MM <message>
    if tokens.len() >= 3
        && tokens[0].len() == 10
        && tokens[0].chars().nth(4) == Some('-')
        && tokens[1].contains(':')
    {
        return Some((
            tokens[0].to_string(),
            tokens[1].to_string(),
            tokens[2..].join(" "),
        ));
    }
    // Format B: HH:MM <message> (defaults to today)
    if tokens[0].contains(':') {
        let today = Local::now().format("%Y-%m-%d").to_string();
        return Some((today, tokens[0].to_string(), tokens[1..].join(" ")));
    }
    None
}

pub fn parse_slash_command(raw: &str) -> ParsedCommand {
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') {
        return ParsedCommand::NaturalLanguage(trimmed.to_string());
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let head = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim().to_string();
    let base = head.split('@').next().unwrap_or(head).to_lowercase();

    match base.as_str() {
        "/start" | "/help" | "/commands" => ParsedCommand::Help,
        "/time" | "/clock" | "/date" => ParsedCommand::Time,
        "/status" | "/sys" => ParsedCommand::Status,
        "/weather" => ParsedCommand::Weather(rest),
        "/search" | "/google" => ParsedCommand::Search(rest),
        "/news" => ParsedCommand::News(rest),
        "/ip" | "/dashboard" => ParsedCommand::Ip,
        "/clipboard" | "/clip" => ParsedCommand::Clipboard(rest),
        "/remind" | "/reminder" => ParsedCommand::Remind(rest),
        "/screenshot" | "/ss" => ParsedCommand::Screenshot,
        "/camera" | "/cam" => ParsedCommand::Camera,
        "/mute" => ParsedCommand::Mute,
        "/unmute" => ParsedCommand::Unmute,
        "/togglemute" => ParsedCommand::ToggleMute,
        "/interrupt" | "/stop" => ParsedCommand::Interrupt,
        "/open" => ParsedCommand::OpenApp(rest),
        "/close" | "/kill" => ParsedCommand::CloseApp(rest),
        "/desktop" => ParsedCommand::Desktop,
        "/type" => ParsedCommand::TypeText(rest),
        "/press" | "/hotkey" => ParsedCommand::PressKey(rest),
        "/url" | "/web" => ParsedCommand::OpenUrl(rest),
        "/youtube" | "/yt" => ParsedCommand::YouTube(rest),
        "/files" | "/ls" => ParsedCommand::Files(rest),
        "/games" => ParsedCommand::Games,
        "/volume" | "/vol" => ParsedCommand::Volume(rest),
        "/volup" => ParsedCommand::VolUp,
        "/voldown" => ParsedCommand::VolDown,
        "/muteaudio" => ParsedCommand::MuteAudio,
        "/playpause" | "/pause" | "/play" => ParsedCommand::PlayPause,
        "/brightness" => ParsedCommand::Brightness(rest),
        "/brightup" => ParsedCommand::Brightness("up".into()),
        "/brightdown" => ParsedCommand::Brightness("down".into()),
        "/darkmode" => ParsedCommand::DarkMode,
        "/wifi" => ParsedCommand::Wifi,
        "/lock" => ParsedCommand::Lock,
        "/screenoff" => ParsedCommand::ScreenOff,
        "/sleep" => ParsedCommand::Sleep(is_confirm_arg(&rest)),
        "/restart" | "/reboot" => ParsedCommand::Restart(is_confirm_arg(&rest)),
        "/shutdown" | "/poweroff" => ParsedCommand::Shutdown(is_confirm_arg(&rest)),
        "/cancelshutdown" | "/abort" => ParsedCommand::CancelShutdown,
        "/quitjarvis" | "/exitjarvis" => ParsedCommand::QuitJarvis(is_confirm_arg(&rest)),
        "/cancel" => ParsedCommand::CancelAction,
        "/logs" => ParsedCommand::Logs,
        "/lockin" => ParsedCommand::LockIn,
        "/unlockin" => ParsedCommand::UnlockIn,
        "/unpair" => ParsedCommand::Unpair,
        "/say" => {
            if rest.is_empty() {
                ParsedCommand::Help
            } else {
                ParsedCommand::NaturalLanguage(rest)
            }
        }
        _ => ParsedCommand::NaturalLanguage(trimmed.to_string()),
    }
}

pub fn is_chat_authorized(chat_id: i64) -> bool {
    config_manager::get_telegram_allowed_chats().contains(&chat_id)
}

pub fn chunk_telegram_message(text: &str, max_len: usize) -> Vec<String> {
    if text.chars().count() <= max_len {
        return vec![text.to_string()];
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut count = 0usize;

    for ch in text.chars() {
        current.push(ch);
        count += 1;
        if count >= max_len {
            chunks.push(std::mem::take(&mut current));
            count = 0;
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn sanitize_filename(name: &str) -> String {
    let base = std::path::Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "file.bin".into()
    } else {
        clean
    }
}

fn local_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

fn confirm_keyboard(confirm_label: &str, confirm_cmd: &str) -> Value {
    json!({
        "inline_keyboard": [[
            { "text": confirm_label, "callback_data": confirm_cmd },
            { "text": "Cancel", "callback_data": "/cancel" }
        ]]
    })
}

fn quick_control_keyboard() -> Value {
    json!({
        "inline_keyboard": [
            [
                { "text": "Time", "callback_data": "/time" },
                { "text": "Status", "callback_data": "/status" },
                { "text": "Screenshot", "callback_data": "/screenshot" }
            ],
            [
                { "text": "Mute / Unmute", "callback_data": "/togglemute" },
                { "text": "Play / Pause", "callback_data": "/playpause" },
                { "text": "Interrupt", "callback_data": "/interrupt" }
            ],
            [
                { "text": "Lock PC", "callback_data": "/lock" },
                { "text": "Restart", "callback_data": "/restart" },
                { "text": "Shutdown", "callback_data": "/shutdown" }
            ]
        ]
    })
}

// ── Telegram Bot API HTTP Helpers ────────────────────────────────────────────

async fn tg_get_me(client: &reqwest::Client, token: &str) -> anyhow::Result<String> {
    let url = format!("https://api.telegram.org/bot{token}/getMe");
    let resp = client.get(&url).send().await?;
    let status = resp.status();
    let body: Value = resp.json().await?;
    if !status.is_success() || !body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let desc = body
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("Invalid token");
        anyhow::bail!("HTTP {}: {desc}", status.as_u16());
    }
    let uname = body
        .get("result")
        .and_then(|r| r.get("username"))
        .and_then(|u| u.as_str())
        .unwrap_or("jarvis_bot")
        .to_string();
    Ok(uname)
}

async fn tg_set_my_commands(client: &reqwest::Client, token: &str) -> anyhow::Result<()> {
    let url = format!("https://api.telegram.org/bot{token}/setMyCommands");
    let payload = json!({
        "commands": [
            { "command": "time", "description": "Current time, date & PC uptime" },
            { "command": "status", "description": "Live CPU, RAM, GPU, Temp & Net" },
            { "command": "screenshot", "description": "Capture desktop screenshot" },
            { "command": "camera", "description": "Capture webcam photo" },
            { "command": "weather", "description": "Live weather for a city" },
            { "command": "news", "description": "Top news headlines" },
            { "command": "search", "description": "Run a web search" },
            { "command": "ip", "description": "PC local IP & dashboard URL" },
            { "command": "clipboard", "description": "Read or set PC clipboard" },
            { "command": "remind", "description": "Schedule a Windows reminder" },
            { "command": "open", "description": "Open an application" },
            { "command": "close", "description": "Close active window or app" },
            { "command": "youtube", "description": "Play a YouTube video on PC" },
            { "command": "url", "description": "Open a website in PC browser" },
            { "command": "volume", "description": "Set PC volume (0-100)" },
            { "command": "volup", "description": "Increase PC volume" },
            { "command": "voldown", "description": "Decrease PC volume" },
            { "command": "muteaudio", "description": "Mute/unmute PC speakers" },
            { "command": "playpause", "description": "Play or pause media" },
            { "command": "brightness", "description": "Brightness up or down" },
            { "command": "darkmode", "description": "Toggle Windows dark mode" },
            { "command": "wifi", "description": "Toggle Wi-Fi on/off" },
            { "command": "desktop", "description": "Show Windows desktop" },
            { "command": "type", "description": "Type text on PC" },
            { "command": "press", "description": "Press key or hotkey combo" },
            { "command": "files", "description": "List desktop/downloads files" },
            { "command": "games", "description": "List installed Steam/Epic games" },
            { "command": "mute", "description": "Mute JARVIS microphone" },
            { "command": "unmute", "description": "Unmute JARVIS microphone" },
            { "command": "interrupt", "description": "Stop JARVIS speaking" },
            { "command": "logs", "description": "View recent Activity Log" },
            { "command": "lock", "description": "Lock Windows screen" },
            { "command": "lockin", "description": "Enter Lock In Mode (full red UI)" },
            { "command": "unlockin", "description": "Exit Lock In Mode" },
            { "command": "screenoff", "description": "Turn off PC display" },
            { "command": "sleep", "description": "Put PC to sleep (confirm)" },
            { "command": "restart", "description": "Restart PC (confirm)" },
            { "command": "shutdown", "description": "Shut down PC (confirm)" },
            { "command": "cancelshutdown", "description": "Abort scheduled shutdown" },
            { "command": "quitjarvis", "description": "Exit JARVIS on PC (confirm)" },
            { "command": "help", "description": "Show all commands & buttons" }
        ]
    });
    let _ = client.post(&url).json(&payload).send().await?;
    Ok(())
}

async fn tg_get_updates(
    client: &reqwest::Client,
    token: &str,
    offset: i64,
) -> anyhow::Result<Vec<Value>> {
    let url = format!("https://api.telegram.org/bot{token}/getUpdates");
    let resp = client
        .post(&url)
        .json(&json!({
            "offset": offset,
            "timeout": 25,
            "allowed_updates": ["message", "callback_query"]
        }))
        .send()
        .await?;
    let status = resp.status();
    let body: Value = resp.json().await?;
    if !status.is_success() || !body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let desc = body
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("getUpdates failed");
        anyhow::bail!("HTTP {}: {desc}", status.as_u16());
    }
    Ok(body
        .get("result")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default())
}

async fn send_text_chunked(
    client: &reqwest::Client,
    token: &str,
    chat_id: i64,
    text: &str,
    reply_markup: Option<Value>,
) -> anyhow::Result<()> {
    let url = format!("https://api.telegram.org/bot{token}/sendMessage");
    let chunks = chunk_telegram_message(text, TELEGRAM_MAX_MSG_LEN);
    let last_idx = chunks.len().saturating_sub(1);
    for (idx, chunk) in chunks.into_iter().enumerate() {
        let mut payload = json!({
            "chat_id": chat_id,
            "text": chunk
        });
        if idx == last_idx {
            if let Some(rm) = &reply_markup {
                payload["reply_markup"] = rm.clone();
            }
        }
        let _ = client.post(&url).json(&payload).send().await?;
    }
    Ok(())
}

async fn tg_send_photo(
    client: &reqwest::Client,
    token: &str,
    chat_id: i64,
    jpeg: Vec<u8>,
    caption: &str,
) -> anyhow::Result<()> {
    let url = format!("https://api.telegram.org/bot{token}/sendPhoto");
    let part = Part::bytes(jpeg)
        .file_name("capture.jpg")
        .mime_str("image/jpeg")?;
    let form = Form::new()
        .text("chat_id", chat_id.to_string())
        .text("caption", caption.to_string())
        .part("photo", part);
    let resp = client.post(&url).multipart(form).send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("sendPhoto HTTP {}", resp.status().as_u16());
    }
    Ok(())
}

async fn tg_send_chat_action(
    client: &reqwest::Client,
    token: &str,
    chat_id: i64,
    action: &str,
) -> anyhow::Result<()> {
    let url = format!("https://api.telegram.org/bot{token}/sendChatAction");
    let _ = client
        .post(&url)
        .json(&json!({ "chat_id": chat_id, "action": action }))
        .send()
        .await?;
    Ok(())
}

async fn tg_answer_callback(
    client: &reqwest::Client,
    token: &str,
    callback_id: &str,
) -> anyhow::Result<()> {
    if callback_id.is_empty() {
        return Ok(());
    }
    let url = format!("https://api.telegram.org/bot{token}/answerCallbackQuery");
    let _ = client
        .post(&url)
        .json(&json!({ "callback_query_id": callback_id }))
        .send()
        .await?;
    Ok(())
}

async fn tg_download_file(
    client: &reqwest::Client,
    token: &str,
    file_id: &str,
) -> anyhow::Result<(Vec<u8>, String)> {
    let meta_url = format!("https://api.telegram.org/bot{token}/getFile");
    let resp = client
        .post(&meta_url)
        .json(&json!({ "file_id": file_id }))
        .send()
        .await?;
    let body: Value = resp.json().await?;
    let file_path = body
        .get("result")
        .and_then(|r| r.get("file_path"))
        .and_then(|p| p.as_str())
        .ok_or_else(|| anyhow::anyhow!("Missing file_path in Telegram getFile"))?;
    let dl_url = format!("https://api.telegram.org/file/bot{token}/{file_path}");
    let bytes = client.get(&dl_url).send().await?.bytes().await?.to_vec();
    Ok((bytes, file_path.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pair_code_single_use_and_validation() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let (itx, _irx) = mpsc::unbounded_channel();
        let ui = UiBridge::new(tx, itx);
        let tg = TelegramHandle::new(ui);

        let code = tg.generate_pair_code();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));

        // Wrong code must fail and not consume
        assert!(!tg.verify_and_consume_pair_code("000000"));
        // Exact code succeeds once
        assert!(tg.verify_and_consume_pair_code(&code));
        // Replay must fail (single-use!)
        assert!(!tg.verify_and_consume_pair_code(&code));
    }

    #[test]
    fn test_parse_pair_and_slash_commands() {
        assert_eq!(parse_pair_command("/pair 482913"), Some("482913"));
        assert_eq!(parse_pair_command("/pair@MyJarvisBot 123456"), Some("123456"));
        assert_eq!(parse_pair_command("/pair"), None);
        assert_eq!(parse_pair_command("hello"), None);

        assert_eq!(parse_slash_command("/time"), ParsedCommand::Time);
        assert_eq!(parse_slash_command("/clock"), ParsedCommand::Time);
        assert_eq!(parse_slash_command("/status"), ParsedCommand::Status);
        assert_eq!(
            parse_slash_command("/screenshot@JarvisBot"),
            ParsedCommand::Screenshot
        );
        assert_eq!(
            parse_slash_command("/open Spotify"),
            ParsedCommand::OpenApp("Spotify".into())
        );
        assert_eq!(
            parse_slash_command("/close discord"),
            ParsedCommand::CloseApp("discord".into())
        );
        assert_eq!(
            parse_slash_command("/volume 45"),
            ParsedCommand::Volume("45".into())
        );
        assert_eq!(parse_slash_command("/shutdown"), ParsedCommand::Shutdown(false));
        assert_eq!(
            parse_slash_command("/shutdown confirm"),
            ParsedCommand::Shutdown(true)
        );
        assert_eq!(parse_slash_command("/restart"), ParsedCommand::Restart(false));
        assert_eq!(
            parse_slash_command("/restart yes"),
            ParsedCommand::Restart(true)
        );
        assert_eq!(
            parse_slash_command("/cancelshutdown"),
            ParsedCommand::CancelShutdown
        );
        assert_eq!(parse_slash_command("/sleep"), ParsedCommand::Sleep(false));
        assert_eq!(
            parse_slash_command("/weather London"),
            ParsedCommand::Weather("London".into())
        );
        assert_eq!(
            parse_slash_command("/youtube lofi beats"),
            ParsedCommand::YouTube("lofi beats".into())
        );
        assert_eq!(
            parse_slash_command("turn off the lights and check weather"),
            ParsedCommand::NaturalLanguage("turn off the lights and check weather".into())
        );

        let r1 = parse_remind_args("18:30 Call Alex").unwrap();
        assert_eq!(r1.1, "18:30");
        assert_eq!(r1.2, "Call Alex");
        let r2 = parse_remind_args("2026-12-25 09:00 Open gifts").unwrap();
        assert_eq!(r2, ("2026-12-25".into(), "09:00".into(), "Open gifts".into()));
    }

    #[test]
    fn test_chunk_telegram_message_respects_limit() {
        let long = "A".repeat(8500);
        let parts = chunk_telegram_message(&long, 3950);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].len(), 3950);
        assert_eq!(parts[1].len(), 3950);
        assert_eq!(parts[2].len(), 600);
    }
}
