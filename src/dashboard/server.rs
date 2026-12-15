//! 1:1 Rust Axum port of `dashboard/server.py`.
//!
//! Serves the Christmas web dashboard on `0.0.0.0:8000` with:
//! - Exact AES-256-CBC command decryption (`SHA-256(sessionKey || b"JARVIS-DASHBOARD-v1")`)
//! - One-time 6-char PIN + QR `/auto-login` + persistent device tokens
//! - WebSocket live log broadcast (`/ws`) + phone mic PCM streaming (`/ws/phone-audio`)
//! - Multipart file upload (`/api/upload`), file listing (`/api/files`), download (`/uploads/:name`)
//! - Embedded `app.html`, `login.html`, `christmas.css`, `christmas.js`, `crypto-js.min.js`.

use std::collections::{HashMap, HashSet};
use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use axum::{
    extract::{
        ws::{Message as WsMsg, WebSocket},
        DefaultBodyLimit, Multipart, Path as AxumPath, Query, State, WebSocketUpgrade,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use rand::Rng;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{broadcast, mpsc, Mutex as AsyncMutex};

use crate::core::paths;
use crate::ui::UiBridge;

pub const PORT: u16 = 8000;
const MAX_UPLOAD_BYTES: usize = 500 * 1024 * 1024;
const AES_SALT: &[u8] = b"JARVIS-DASHBOARD-v1";
const KEY_CHARS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

const APP_HTML: &str = include_str!("../../assets/dashboard/static/app.html");
const LOGIN_HTML: &str = include_str!("../../assets/dashboard/static/login.html");
const CHRISTMAS_CSS: &str = include_str!("../../assets/dashboard/static/christmas.css");
const CHRISTMAS_JS: &str = include_str!("../../assets/dashboard/static/christmas.js");
const CRYPTO_JS: &str = include_str!("../../assets/dashboard/static/crypto-js.min.js");

type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;

pub fn derive_aes_key(session_key: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(session_key.as_bytes());
    hasher.update(AES_SALT);
    let digest = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    key
}

pub fn decrypt_cbc(aes_key: &[u8; 32], enc_b64: &str) -> Option<String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(enc_b64.trim())
        .ok()?;
    if raw.len() < 32 {
        return None;
    }
    let iv = &raw[..16];
    let mut ct = raw[16..].to_vec();
    let dec = Aes256CbcDec::new(aes_key.into(), iv.into());
    let plain = dec.decrypt_padded_mut::<Pkcs7>(&mut ct).ok()?;
    String::from_utf8(plain.to_vec()).ok()
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn rand_token(len: usize) -> String {
    const ALPHA: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| ALPHA[rng.gen_range(0..ALPHA.len())] as char)
        .collect()
}

pub fn local_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") && !ip.starts_with("169.254.") {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn safe_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("upload");
    let re = Regex::new(r#"[<>:"/\\|?*\x00-\x1f]"#).unwrap();
    let cleaned = re.replace_all(base, "_").trim_matches(|c| c == '.' || c == ' ').to_string();
    if cleaned.is_empty() {
        "upload".to_string()
    } else {
        cleaned
    }
}

struct DashboardInner {
    uploads_dir: PathBuf,
    tokens: Mutex<HashSet<String>>,
    token_keys: Mutex<HashMap<String, String>>,
    aes_cache: Mutex<HashMap<String, [u8; 32]>>,
    pending_keys: Mutex<HashMap<String, f64>>,
    device_sessions: Mutex<HashMap<String, String>>,
    history: Mutex<Vec<Value>>,
    ws_bcast: broadcast::Sender<Value>,
    cmd_tx: mpsc::UnboundedSender<String>,
    cmd_rx: AsyncMutex<Option<mpsc::UnboundedReceiver<String>>>,
    phone_audio_tx: mpsc::Sender<Vec<u8>>,
    phone_audio_rx: AsyncMutex<Option<mpsc::Receiver<Vec<u8>>>>,
    ui: UiBridge,
}

#[derive(Clone)]
pub struct DashboardHandle {
    inner: Arc<DashboardInner>,
}

impl DashboardHandle {
    pub fn new(ui: UiBridge) -> Self {
        let (ws_bcast, _) = broadcast::channel(256);
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (phone_audio_tx, phone_audio_rx) = mpsc::channel(200);
        Self {
            inner: Arc::new(DashboardInner {
                uploads_dir: paths::uploads_dir(),
                tokens: Mutex::new(HashSet::new()),
                token_keys: Mutex::new(HashMap::new()),
                aes_cache: Mutex::new(HashMap::new()),
                pending_keys: Mutex::new(HashMap::new()),
                device_sessions: Mutex::new(HashMap::new()),
                history: Mutex::new(Vec::new()),
                ws_bcast,
                cmd_tx,
                cmd_rx: AsyncMutex::new(Some(cmd_rx)),
                phone_audio_tx,
                phone_audio_rx: AsyncMutex::new(Some(phone_audio_rx)),
                ui,
            }),
        }
    }

    pub fn new_key(&self, expiry_secs: f64) -> String {
        let now = now_secs();
        let mut pending = self.inner.pending_keys.lock();
        pending.retain(|_, exp| *exp > now);
        let mut rng = rand::thread_rng();
        let key: String = (0..6)
            .map(|_| KEY_CHARS[rng.gen_range(0..KEY_CHARS.len())] as char)
            .collect();
        pending.insert(key.clone(), now + expiry_secs);
        key
    }

    pub fn get_url(&self) -> String {
        format!("http://{}:{}", local_ip(), PORT)
    }

    pub fn get_manual_url(&self) -> String {
        format!("{}:{}", local_ip(), PORT)
    }

    /// Generate `(url, key, qr_url, manual_url)` matching Python `_make_remote_key`.
    pub fn make_remote_key(&self) -> (String, String, String, String) {
        let key = self.new_key(600.0);
        let url = self.get_url();
        let qr_url = format!("{url}/auto-login?key={key}");
        let manual = self.get_manual_url();
        (url, key, qr_url, manual)
    }

    pub async fn broadcast(&self, msg: Value) {
        {
            let mut h = self.inner.history.lock();
            h.push(msg.clone());
            if h.len() > 300 {
                let drop_n = h.len() - 300;
                h.drain(0..drop_n);
            }
        }
        let _ = self.inner.ws_bcast.send(msg);
    }

    pub async fn take_command_receiver(&self) -> Option<mpsc::UnboundedReceiver<String>> {
        self.inner.cmd_rx.lock().await.take()
    }

    pub async fn restore_command_receiver(&self, rx: mpsc::UnboundedReceiver<String>) {
        *self.inner.cmd_rx.lock().await = Some(rx);
    }

    pub async fn take_phone_audio_receiver(&self) -> Option<mpsc::Receiver<Vec<u8>>> {
        self.inner.phone_audio_rx.lock().await.take()
    }

    pub async fn restore_phone_audio_receiver(&self, rx: mpsc::Receiver<Vec<u8>>) {
        *self.inner.phone_audio_rx.lock().await = Some(rx);
    }

    fn is_authorized(&self, headers: &HeaderMap) -> Option<String> {
        let auth = headers
            .get(header::AUTHORIZATION)?
            .to_str()
            .ok()?
            .strip_prefix("Bearer ")?
            .trim()
            .to_string();
        if !auth.is_empty() && self.inner.tokens.lock().contains(&auth) {
            Some(auth)
        } else {
            None
        }
    }

    fn aes_for_session(&self, sk: &str) -> [u8; 32] {
        let mut cache = self.inner.aes_cache.lock();
        if let Some(k) = cache.get(sk) {
            return *k;
        }
        let k = derive_aes_key(sk);
        cache.insert(sk.to_string(), k);
        k
    }

    fn decrypt_for_token(&self, token: &str, enc_b64: &str) -> Option<String> {
        let sk = self.inner.token_keys.lock().get(token)?.clone();
        let key = self.aes_for_session(&sk);
        decrypt_cbc(&key, enc_b64)
    }

    pub fn build_router(&self) -> Router {
        Router::new()
            .route("/", get(index_page))
            .route("/login", get(login_page).post(login_post))
            .route("/auto-login", get(auto_login))
            .route("/api/device-login", post(device_login))
            .route("/api/revoke-devices", post(revoke_devices))
            .route("/api/command", post(command_post))
            .route("/api/wake", post(wake_post))
            .route("/api/upload", post(upload_file))
            .route("/api/files", get(list_files))
            .route("/uploads/:filename", get(download_file))
            .route("/ws", get(ws_handler))
            .route("/ws/phone-audio", get(phone_audio_ws_handler))
            .route("/static/crypto.js", get(serve_crypto_js))
            .route("/static/christmas.css", get(serve_christmas_css))
            .route("/static/christmas.js", get(serve_christmas_js))
            .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
            .with_state(self.clone())
    }

    pub async fn serve(self) {
        let router = self.build_router();
        let addr = SocketAddr::from(([0, 0, 0, 0], PORT));
        match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => {
                self.inner.ui.write_log(&format!(
                    "SYS: Remote Dashboard active at http://{}:{PORT}",
                    local_ip()
                ));
                let _ = axum::serve(listener, router).await;
            }
            Err(e) => {
                self.inner.ui.write_log(&format!(
                    "SYS: Dashboard port {PORT} unavailable ({e})"
                ));
            }
        }
    }
}

async fn index_page() -> Html<String> {
    let html = APP_HTML
        .replace("__IP__", &local_ip())
        .replace("__PORT__", &PORT.to_string());
    Html(html)
}

async fn login_page() -> Html<&'static str> {
    Html(LOGIN_HTML)
}

async fn serve_crypto_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        CRYPTO_JS,
    )
}

async fn serve_christmas_css() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        CHRISTMAS_CSS,
    )
}

async fn serve_christmas_js() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        CHRISTMAS_JS,
    )
}

#[derive(Deserialize)]
struct LoginReq {
    pin: Option<String>,
}

async fn login_post(State(st): State<DashboardHandle>, Json(body): Json<LoginReq>) -> Response {
    let entered = body.pin.unwrap_or_default().trim().to_uppercase();
    let now = now_secs();
    let valid = {
        let mut pend = st.inner.pending_keys.lock();
        if pend.get(&entered).copied().unwrap_or(0.0) > now {
            pend.remove(&entered);
            true
        } else {
            false
        }
    };
    if valid {
        let tok = rand_token(43);
        st.inner.tokens.lock().insert(tok.clone());
        st.inner.token_keys.lock().insert(tok.clone(), entered.clone());
        st.aes_for_session(&entered);
        st.inner.ui.notify_phone_connected();
        st.broadcast(json!({"type": "sys", "text": "Remote connection established."}))
            .await;
        return (StatusCode::OK, Json(json!({"ok": true, "token": tok}))).into_response();
    }
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({"ok": false, "error": "Invalid or expired key"})),
    )
        .into_response()
}

#[derive(Deserialize)]
struct KeyQuery {
    key: Option<String>,
}

async fn auto_login(State(st): State<DashboardHandle>, Query(q): Query<KeyQuery>) -> Html<String> {
    let key = q.key.unwrap_or_default().trim().to_uppercase();
    let now = now_secs();
    let valid = {
        let mut pend = st.inner.pending_keys.lock();
        if !key.is_empty() && pend.get(&key).copied().unwrap_or(0.0) > now {
            pend.remove(&key);
            true
        } else {
            false
        }
    };
    if !valid {
        return Html(r#"<!DOCTYPE html>
<html><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width">
<style>body{background:#07090f;color:#dde3ed;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;text-align:center}h2{color:#f87171;margin-bottom:12px}p{color:#5e6a7e;font-size:14px}</style></head>
<body><div><h2>Link Expired</h2><p>Press <strong style="color:#dde3ed">Remote Control</strong> in JARVIS to get a new QR code.</p></div></body></html>"#.to_string());
    }

    let tok = rand_token(43);
    let dev_tok = rand_token(43);
    st.inner.tokens.lock().insert(tok.clone());
    st.inner.token_keys.lock().insert(tok.clone(), key.clone());
    st.aes_for_session(&key);
    st.inner
        .device_sessions
        .lock()
        .insert(dev_tok.clone(), key.clone());
    st.inner.ui.notify_phone_connected();
    st.broadcast(json!({"type": "sys", "text": "Remote connection established via QR code."}))
        .await;

    Html(format!(
        r#"<!DOCTYPE html>
<html><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width">
<style>body{{background:#07090f;color:#dde3ed;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;text-align:center}}p{{color:#5e6a7e;font-size:14px}}</style></head>
<body><script>
sessionStorage.setItem('jarvis_token','{tok}');
sessionStorage.setItem('jarvis_key','{key}');
localStorage.setItem('jarvis_device_token','{dev_tok}');
setTimeout(function(){{location.replace('/')}},400);
</script><p>Connecting to JARVIS…</p></body></html>"#
    ))
}

#[derive(Deserialize)]
struct DeviceLoginReq {
    device_token: Option<String>,
}

async fn device_login(
    State(st): State<DashboardHandle>,
    Json(body): Json<DeviceLoginReq>,
) -> Response {
    let dev_tok = body.device_token.unwrap_or_default().trim().to_string();
    let sk = st.inner.device_sessions.lock().get(&dev_tok).cloned();
    let Some(session_key) = sk else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"ok": false}))).into_response();
    };
    let tok = rand_token(43);
    st.inner.tokens.lock().insert(tok.clone());
    st.inner
        .token_keys
        .lock()
        .insert(tok.clone(), session_key.clone());
    st.aes_for_session(&session_key);
    st.inner.ui.notify_phone_connected();
    st.broadcast(json!({"type": "sys", "text": "Known device reconnected automatically."}))
        .await;
    (
        StatusCode::OK,
        Json(json!({"ok": true, "token": tok, "key": session_key})),
    )
        .into_response()
}

async fn revoke_devices(State(st): State<DashboardHandle>, headers: HeaderMap) -> Response {
    if st.is_authorized(&headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    }
    let count = {
        let mut ds = st.inner.device_sessions.lock();
        let n = ds.len();
        ds.clear();
        n
    };
    st.inner.tokens.lock().clear();
    st.inner.token_keys.lock().clear();
    (StatusCode::OK, Json(json!({"ok": true, "revoked": count}))).into_response()
}

#[derive(Deserialize)]
struct CommandReq {
    enc: Option<String>,
    text: Option<String>,
}

async fn command_post(
    State(st): State<DashboardHandle>,
    headers: HeaderMap,
    Json(body): Json<CommandReq>,
) -> Response {
    let Some(tok) = st.is_authorized(&headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    };
    let text = if let Some(enc) = body.enc.filter(|s| !s.is_empty()) {
        match st.decrypt_for_token(&tok, &enc) {
            Some(t) => t,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": "Decryption failed"})),
                )
                    .into_response()
            }
        }
    } else {
        body.text.unwrap_or_default().trim().to_string()
    };
    if !text.is_empty() {
        let _ = st.inner.cmd_tx.send(text);
    }
    (StatusCode::OK, Json(json!({"ok": true}))).into_response()
}

async fn wake_post(State(st): State<DashboardHandle>, headers: HeaderMap) -> Response {
    if st.is_authorized(&headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    }
    (StatusCode::OK, Json(json!({"ok": true}))).into_response()
}

async fn upload_file(
    State(st): State<DashboardHandle>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    if st.is_authorized(&headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    }
    while let Ok(Some(field)) = multipart.next_field().await {
        let fname = field.file_name().unwrap_or("upload").to_string();
        let safe = safe_filename(&fname);
        let mut dest = st.inner.uploads_dir.join(&safe);
        let stem = Path::new(&safe)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("upload")
            .to_string();
        let ext = Path::new(&safe)
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        let mut counter = 1u32;
        while dest.exists() {
            dest = st.inner.uploads_dir.join(format!("{stem}_{counter}{ext}"));
            counter += 1;
        }
        match field.bytes().await {
            Ok(bytes) => {
                if bytes.len() > MAX_UPLOAD_BYTES {
                    return (
                        StatusCode::PAYLOAD_TOO_LARGE,
                        Json(json!({"error": "File too large"})),
                    )
                        .into_response();
                }
                if let Err(e) = std::fs::write(&dest, &bytes) {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({"error": e.to_string()})),
                    )
                        .into_response();
                }
                let final_name = dest
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&safe)
                    .to_string();
                st.inner
                    .ui
                    .set_current_file(Some(dest.display().to_string()));
                st.broadcast(json!({
                    "type": "file_received",
                    "name": final_name,
                    "size": bytes.len(),
                    "saved_to": st.inner.uploads_dir.to_string_lossy(),
                }))
                .await;
                return (
                    StatusCode::OK,
                    Json(json!({"ok": true, "name": final_name, "size": bytes.len()})),
                )
                    .into_response();
            }
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": e.to_string()})),
                )
                    .into_response();
            }
        }
    }
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"error": "No file field found"})),
    )
        .into_response()
}

async fn list_files(State(st): State<DashboardHandle>, headers: HeaderMap) -> Response {
    if st.is_authorized(&headers).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    }
    let mut entries: Vec<(SystemTime, String, u64)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&st.inner.uploads_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Ok(meta) = p.metadata() {
                    let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
                    let name = e.file_name().to_string_lossy().to_string();
                    entries.push((mtime, name, meta.len()));
                }
            }
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    let files: Vec<Value> = entries
        .into_iter()
        .map(|(_, name, size)| json!({"name": name, "size": size}))
        .collect();
    (StatusCode::OK, Json(json!({"files": files}))).into_response()
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

async fn download_file(
    State(st): State<DashboardHandle>,
    AxumPath(filename): AxumPath<String>,
    Query(q): Query<TokenQuery>,
) -> Response {
    let tok = q.token.unwrap_or_default().trim().to_string();
    if tok.is_empty() || !st.inner.tokens.lock().contains(&tok) {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response();
    }
    if filename.contains(['/', '\\', '\0', '"', '\r', '\n']) || filename.contains("..") {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "Invalid filename"}))).into_response();
    }
    let safe = safe_filename(&filename);
    let path = st.inner.uploads_dir.join(&safe);
    let Ok(base_canon) = std::fs::canonicalize(&st.inner.uploads_dir) else {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "Not found"}))).into_response();
    };
    let Ok(file_canon) = std::fs::canonicalize(&path) else {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "Not found"}))).into_response();
    };
    if !file_canon.starts_with(&base_canon) || !file_canon.is_file() {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "Not found"}))).into_response();
    }
    let header_name: String = safe
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    match std::fs::read(&file_canon) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{header_name}\""),
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(st): State<DashboardHandle>,
    Query(q): Query<TokenQuery>,
) -> Response {
    let tok = q.token.unwrap_or_default().trim().to_string();
    if tok.is_empty() || !st.inner.tokens.lock().contains(&tok) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    ws.on_upgrade(move |socket| handle_ws(socket, st, tok))
}

async fn handle_ws(socket: WebSocket, st: DashboardHandle, tok: String) {
    let (mut sender, mut receiver) = socket.split();
    let history: Vec<Value> = {
        let h = st.inner.history.lock();
        h.iter().rev().take(50).rev().cloned().collect()
    };
    for entry in history {
        if sender.send(WsMsg::Text(entry.to_string())).await.is_err() {
            return;
        }
    }
    let mut bcast_rx = st.inner.ws_bcast.subscribe();

    let send_task = tokio::spawn(async move {
        while let Ok(msg) = bcast_rx.recv().await {
            if sender.send(WsMsg::Text(msg.to_string())).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        if let WsMsg::Text(txt) = msg {
            if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                if val.get("type").and_then(|v| v.as_str()) == Some("command") {
                    let enc = val.get("enc").and_then(|v| v.as_str()).unwrap_or("");
                    let cmd = if !enc.is_empty() {
                        st.decrypt_for_token(&tok, enc)
                    } else {
                        val.get("text")
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_string())
                    };
                    if let Some(t) = cmd.filter(|s| !s.is_empty()) {
                        let _ = st.inner.cmd_tx.send(t);
                    }
                }
            }
        }
    }
    send_task.abort();
}

async fn phone_audio_ws_handler(
    ws: WebSocketUpgrade,
    State(st): State<DashboardHandle>,
    Query(q): Query<TokenQuery>,
) -> Response {
    let tok = q.token.unwrap_or_default().trim().to_string();
    if tok.is_empty() || !st.inner.tokens.lock().contains(&tok) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    ws.on_upgrade(move |socket| handle_phone_audio_ws(socket, st))
}

async fn handle_phone_audio_ws(mut socket: WebSocket, st: DashboardHandle) {
    st.broadcast(json!({"type": "sys", "text": "Phone microphone live."}))
        .await;
    while let Some(Ok(msg)) = socket.next().await {
        if let WsMsg::Binary(bytes) = msg {
            let _ = st.inner.phone_audio_tx.try_send(bytes);
        }
    }
    st.broadcast(json!({"type": "sys", "text": "Phone microphone stopped."}))
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::BlockEncryptMut;

    #[test]
    fn test_aes_256_cbc_roundtrip() {
        type Aes256CbcEnc = cbc::Encryptor<aes::Aes256>;
        let sk = "A7K9P2";
        let key = derive_aes_key(sk);
        let iv = [7u8; 16];
        let pt = b"Turn on the Christmas lights, Jarvis!";
        let mut buf = vec![0u8; pt.len() + 16];
        buf[..pt.len()].copy_from_slice(pt);
        let ct = Aes256CbcEnc::new(&key.into(), &iv.into())
            .encrypt_padded_mut::<Pkcs7>(&mut buf, pt.len())
            .unwrap();
        let mut combined = iv.to_vec();
        combined.extend_from_slice(ct);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&combined);
        let out = decrypt_cbc(&key, &b64).expect("should decrypt cleanly");
        assert_eq!(out, "Turn on the Christmas lights, Jarvis!");
    }
}
