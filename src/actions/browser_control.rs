//! 1:1 port of `actions/browser_control.py` (all 21 actions: native browser launch
//! + real Chromium/Edge Chrome DevTools Protocol (CDP) WebSocket automation).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::core::paths::{configure_hidden, desktop_dir};
use crate::ui::UiBridge;

fn port_for_browser(browser: &str) -> u16 {
    match browser {
        "edge" => 9223,
        "brave" => 9224,
        "operagx" => 9225,
        "opera" => 9226,
        "vivaldi" => 9227,
        _ => 9222,
    }
}

struct CdpSession {
    port: u16,
    child: Option<Child>,
}

struct BrowserRegistry {
    sessions: HashMap<String, CdpSession>,
    active_browser: String,
    last_native_url: String,
}

fn prune_dead_sessions(reg: &mut BrowserRegistry) {
    reg.sessions.retain(|_, s| {
        if let Some(child) = s.child.as_mut() {
            matches!(child.try_wait(), Ok(None))
        } else {
            true
        }
    });
}

static REGISTRY: OnceLock<Mutex<BrowserRegistry>> = OnceLock::new();

fn registry() -> &'static Mutex<BrowserRegistry> {
    REGISTRY.get_or_init(|| {
        Mutex::new(BrowserRegistry {
            sessions: HashMap::new(),
            active_browser: "chrome".to_string(),
            last_native_url: String::new(),
        })
    })
}

fn normalize_browser(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "" => String::new(),
        "google chrome" | "google-chrome" | "chrome" => "chrome".into(),
        "microsoft edge" | "ms edge" | "msedge" | "edge" => "edge".into(),
        "mozilla firefox" | "firefox" => "firefox".into(),
        "opera gx" | "opera_gx" | "operagx" => "operagx".into(),
        "opera" => "opera".into(),
        "brave" => "brave".into(),
        "vivaldi" => "vivaldi".into(),
        other => other.to_string(),
    }
}

pub fn normalize_url(raw: &str) -> String {
    let u = raw.trim();
    if u.is_empty() {
        return "about:blank".to_string();
    }
    if u.contains("://") {
        u.to_string()
    } else if !u.contains('.') {
        format!("https://{u}.com")
    } else {
        format!("https://{u}")
    }
}

fn find_browser_exe(browser: &str) -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    let pf = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    let pf86 = std::env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));

    let candidates: Vec<PathBuf> = match browser {
        "chrome" => vec![
            pf.join(r"Google\Chrome\Application\chrome.exe"),
            pf86.join(r"Google\Chrome\Application\chrome.exe"),
            local.join(r"Google\Chrome\Application\chrome.exe"),
        ],
        "edge" => vec![
            pf86.join(r"Microsoft\Edge\Application\msedge.exe"),
            pf.join(r"Microsoft\Edge\Application\msedge.exe"),
        ],
        "brave" => vec![
            pf.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            local.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
        ],
        "firefox" => vec![
            pf.join(r"Mozilla Firefox\firefox.exe"),
            pf86.join(r"Mozilla Firefox\firefox.exe"),
        ],
        "opera" => vec![
            local.join(r"Programs\Opera\opera.exe"),
            pf.join(r"Opera\opera.exe"),
        ],
        "operagx" => vec![local.join(r"Programs\Opera GX\opera.exe")],
        "vivaldi" => vec![local.join(r"Vivaldi\Application\vivaldi.exe")],
        _ => vec![],
    };
    candidates.into_iter().find(|p| p.is_file())
}

async fn ensure_cdp_ws_url(browser: &str) -> anyhow::Result<String> {
    let port = {
        let mut reg = registry().lock();
        prune_dead_sessions(&mut reg);
        if !reg.sessions.contains_key(browser) {
            let exe = find_browser_exe(browser)
                .or_else(|| find_browser_exe("chrome"))
                .or_else(|| find_browser_exe("edge"))
                .ok_or_else(|| anyhow::anyhow!("No Chromium/Edge browser found for automation"))?;
            let profile_dir = dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".jarvis_profiles")
                .join(format!("cdp_{browser}"));
            let _ = std::fs::create_dir_all(&profile_dir);
            let port = port_for_browser(browser);
            let mut cmd = Command::new(&exe);
            configure_hidden(&mut cmd);
            let child = cmd
                .args([
                    &format!("--remote-debugging-port={port}"),
                    &format!("--user-data-dir={}", profile_dir.display()),
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--start-maximized",
                    "about:blank",
                ])
                .spawn()?;
            reg.sessions.insert(
                browser.to_string(),
                CdpSession {
                    port,
                    child: Some(child),
                },
            );
            reg.active_browser = browser.to_string();
        }
        reg.sessions[browser].port
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()?;
    for _ in 0..20 {
        if let Ok(resp) = client
            .get(format!("http://127.0.0.1:{port}/json/list"))
            .send()
            .await
        {
            if let Ok(arr) = resp.json::<Vec<Value>>().await {
                if let Some(ws) = arr
                    .iter()
                    .find(|t| t.get("type").and_then(|v| v.as_str()) == Some("page"))
                    .and_then(|t| t.get("webSocketDebuggerUrl"))
                    .and_then(|v| v.as_str())
                {
                    return Ok(ws.to_string());
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    anyhow::bail!("Timed out connecting to browser CDP on port {port}")
}

async fn cdp_call(browser: &str, method: &str, params: Value) -> anyhow::Result<Value> {
    let ws_url = ensure_cdp_ws_url(browser).await?;
    let (mut ws, _) = connect_async(&ws_url).await?;
    let req = json!({ "id": 1, "method": method, "params": params });
    ws.send(Message::Text(req.to_string().into())).await?;
    let res = tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(Ok(msg)) = ws.next().await {
            if let Message::Text(t) = msg {
                if let Ok(v) = serde_json::from_str::<Value>(&t) {
                    if v.get("id").and_then(|x| x.as_u64()) == Some(1) {
                        return Ok(v);
                    }
                }
            }
        }
        anyhow::bail!("CDP socket closed before reply")
    })
    .await??;
    let _ = ws.close(None).await;
    Ok(res)
}

async fn cdp_eval(browser: &str, expr: &str) -> anyhow::Result<String> {
    let res = cdp_call(
        browser,
        "Runtime.evaluate",
        json!({ "expression": expr, "returnByValue": true, "awaitPromise": true }),
    )
    .await?;
    let val = &res["result"]["result"]["value"];
    Ok(val
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or_else(|| val.to_string()))
}

fn search_url(query: &str, engine: &str) -> String {
    let enc = urlencoding::encode(query).replace("%20", "+");
    match engine.trim().to_lowercase().as_str() {
        "bing" => format!("https://www.bing.com/search?q={enc}"),
        "duckduckgo" => format!("https://duckduckgo.com/?q={enc}"),
        "yandex" => format!("https://yandex.com/search/?text={enc}"),
        _ => format!("https://www.google.com/search?q={enc}"),
    }
}

pub async fn run(params: &Value, ui: &UiBridge) -> String {
    let action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let req_browser = normalize_browser(
        params
            .get("browser")
            .or_else(|| params.get("target"))
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let browser = if !req_browser.is_empty() {
        req_browser.clone()
    } else {
        registry().lock().active_browser.clone()
    };

    let result = match action.as_str() {
        "switch" => {
            if req_browser.is_empty() {
                "Please specify a browser.".to_string()
            } else {
                registry().lock().active_browser = req_browser.clone();
                format!("Active browser → {req_browser}")
            }
        }
        "list_browsers" => {
            let mut reg = registry().lock();
            prune_dead_sessions(&mut reg);
            if reg.sessions.is_empty() {
                "No active browser sessions.".to_string()
            } else {
                let lines: Vec<String> = reg
                    .sessions
                    .keys()
                    .map(|k| {
                        let mark = if *k == reg.active_browser { " ◀ active" } else { "" };
                        format!("  • {k}{mark}")
                    })
                    .collect();
                format!("Open browsers:\n{}", lines.join("\n"))
            }
        }
        "close_all" => {
            let mut reg = registry().lock();
            let names: Vec<String> = reg.sessions.keys().cloned().collect();
            for (_, mut s) in reg.sessions.drain() {
                if let Some(mut c) = s.child.take() {
                    let _ = c.kill();
                }
            }
            if names.is_empty() {
                "All browsers closed: none".to_string()
            } else {
                format!("All browsers closed: {}", names.join(", "))
            }
        }
        "close" => {
            let mut reg = registry().lock();
            if let Some(mut s) = reg.sessions.remove(&browser) {
                if let Some(mut c) = s.child.take() {
                    let _ = c.kill();
                }
                format!("{browser} closed.")
            } else {
                format!("No active session for: {browser}")
            }
        }
        "go_to" | "search" | "new_tab" => {
            let url = if action == "search" {
                let q = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let eng = params
                    .get("engine")
                    .and_then(|v| v.as_str())
                    .unwrap_or("google");
                search_url(q, eng)
            } else {
                let raw = params.get("url").and_then(|v| v.as_str()).unwrap_or("");
                if raw.is_empty() && action == "new_tab" {
                    "about:blank".to_string()
                } else {
                    normalize_url(raw)
                }
            };

            let has_cdp = {
                let mut reg = registry().lock();
                prune_dead_sessions(&mut reg);
                reg.sessions.contains_key(&browser)
            };
            if has_cdp {
                let res = if action == "new_tab" {
                    cdp_call(&browser, "Target.createTarget", json!({ "url": url })).await
                } else {
                    cdp_call(&browser, "Page.navigate", json!({ "url": url })).await
                };
                match res {
                    Ok(_) => format!("Opened: {url}"),
                    Err(e) => format!("Could not open: {url} ({e})"),
                }
            } else {
                let launched = if let Some(exe) = find_browser_exe(&browser) {
                    let mut cmd = Command::new(&exe);
                    configure_hidden(&mut cmd);
                    cmd.arg(&url).spawn().is_ok()
                } else {
                    open::that(&url).is_ok()
                };
                if launched {
                    if url != "about:blank" {
                        registry().lock().last_native_url = url.clone();
                    }
                    format!("Opened in {browser}: {url}")
                } else {
                    format!("Could not open a browser for: {url}")
                }
            }
        }
        "get_text" => {
            let resume = {
                let mut reg = registry().lock();
                if !reg.sessions.contains_key(&browser) && !reg.last_native_url.is_empty() {
                    Some(std::mem::take(&mut reg.last_native_url))
                } else {
                    None
                }
            };
            if let Some(u) = resume {
                let _ = cdp_call(&browser, "Page.navigate", json!({ "url": u })).await;
                tokio::time::sleep(Duration::from_millis(1200)).await;
            }
            match cdp_eval(
                &browser,
                "(document.body && document.body.innerText || '').slice(0, 4000)",
            )
            .await
            {
                Ok(t) => t,
                Err(e) => format!("Could not get page text: {e}"),
            }
        }
        "get_url" => cdp_eval(&browser, "window.location.href")
            .await
            .unwrap_or_else(|e| format!("Browser error (get_url): {e}")),
        "click" => {
            let text = params.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let sel = params
                .get("selector")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !text.is_empty() {
                let esc = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
                let js = format!(
                    "(() => {{ const t = {esc}.toLowerCase(); for (const el of document.querySelectorAll('a,button,[role=button],input,span,div')) {{ if ((el.innerText||'').toLowerCase().includes(t)) {{ el.click(); return 'OK'; }} }} return 'NOT_FOUND'; }})()"
                );
                match cdp_eval(&browser, &js).await {
                    Ok(r) if r == "OK" => format!("Clicked text: '{text}'"),
                    _ => format!("Element not found: '{text}'"),
                }
            } else if !sel.is_empty() {
                let esc = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".into());
                let js = format!(
                    "(() => {{ const el = document.querySelector({esc}); if (el) {{ el.click(); return 'OK'; }} return 'NOT_FOUND'; }})()"
                );
                match cdp_eval(&browser, &js).await {
                    Ok(r) if r == "OK" => format!("Clicked selector: {sel}"),
                    _ => format!("Element not found: {sel}"),
                }
            } else {
                "No selector or text provided.".to_string()
            }
        }
        "smart_click" => {
            let desc = params
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let esc = serde_json::to_string(desc).unwrap_or_else(|_| "\"\"".into());
            let js = format!(
                "(() => {{ const d = {esc}.toLowerCase(); for (const el of document.querySelectorAll('button,a,input,[role=button],[role=link],[role=tab],[aria-label]')) {{ const hay = ((el.innerText||'')+' '+(el.getAttribute('aria-label')||'')+' '+(el.getAttribute('title')||'')+' '+(el.getAttribute('placeholder')||'')).toLowerCase(); if (hay.includes(d)) {{ el.click(); return 'OK'; }} }} return 'NOT_FOUND'; }})()"
            );
            match cdp_eval(&browser, &js).await {
                Ok(r) if r == "OK" => format!("Clicked: '{desc}'"),
                _ => format!("Could not find element: '{desc}'"),
            }
        }
        "type" | "smart_type" => {
            let text = params.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let target = params
                .get("selector")
                .or_else(|| params.get("description"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let esc_t = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
            let esc_s = serde_json::to_string(target).unwrap_or_else(|_| "\"\"".into());
            let js = format!(
                "(() => {{ let el = {esc_s} ? document.querySelector({esc_s}) : document.activeElement; \
                 if (!el && {esc_s}) {{ const d={esc_s}.toLowerCase(); el=[...document.querySelectorAll('input,textarea')].find(x=>((x.placeholder||'')+' '+(x.ariaLabel||'')+' '+(x.name||'')).toLowerCase().includes(d)); }} \
                 if (!el) return 'NOT_FOUND'; el.focus(); el.value = {esc_t}; el.dispatchEvent(new Event('input', {{bubbles:true}})); return 'OK'; }})()"
            );
            match cdp_eval(&browser, &js).await {
                Ok(r) if r == "OK" => "Text typed.".to_string(),
                _ => format!("Could not find input: '{target}'"),
            }
        }
        "fill_form" => {
            let mut results = Vec::new();
            if let Some(fields) = params.get("fields").and_then(|v| v.as_object()) {
                for (sel, val) in fields {
                    let vstr = val.as_str().unwrap_or("");
                    let es = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".into());
                    let ev = serde_json::to_string(vstr).unwrap_or_else(|_| "\"\"".into());
                    let js = format!(
                        "(() => {{ const el=document.querySelector({es}); if(!el) return 'ERR'; el.value={ev}; el.dispatchEvent(new Event('input',{{bubbles:true}})); return 'OK'; }})()"
                    );
                    match cdp_eval(&browser, &js).await {
                        Ok(r) if r == "OK" => results.push(format!("✓ {sel}")),
                        _ => results.push(format!("✗ {sel}")),
                    }
                }
            }
            format!("Form filled: {}", results.join(", "))
        }
        "scroll" => {
            let dir = params
                .get("direction")
                .and_then(|v| v.as_str())
                .unwrap_or("down");
            let amt = params.get("amount").and_then(|v| v.as_i64()).unwrap_or(500);
            let dy = if dir == "up" { -amt } else { amt };
            let _ = cdp_eval(&browser, &format!("window.scrollBy(0, {dy})")).await;
            format!("Scrolled {dir}.")
        }
        "press" => {
            let key = params
                .get("key")
                .and_then(|v| v.as_str())
                .unwrap_or("Enter");
            let _ = cdp_call(
                &browser,
                "Input.dispatchKeyEvent",
                json!({ "type": "keyDown", "key": key }),
            )
            .await;
            let _ = cdp_call(
                &browser,
                "Input.dispatchKeyEvent",
                json!({ "type": "keyUp", "key": key }),
            )
            .await;
            format!("Pressed: {key}")
        }
        "close_tab" => {
            let _ = cdp_eval(&browser, "window.close()").await;
            "Tab closed.".to_string()
        }
        "screenshot" => {
            let save_path = params
                .get("path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| desktop_dir().join("jarvis_screenshot.png"));
            match cdp_call(&browser, "Page.captureScreenshot", json!({ "format": "png" })).await {
                Ok(v) => {
                    if let Some(b64) = v["result"]["data"].as_str() {
                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                            let _ = std::fs::write(&save_path, bytes);
                            format!("Screenshot saved: {}", save_path.display())
                        } else {
                            "Screenshot decode failed.".to_string()
                        }
                    } else {
                        "Screenshot returned no data.".to_string()
                    }
                }
                Err(e) => format!("Screenshot error: {e}"),
            }
        }
        "back" => {
            let _ = cdp_eval(&browser, "window.history.back()").await;
            "Navigated back.".to_string()
        }
        "forward" => {
            let _ = cdp_eval(&browser, "window.history.forward()").await;
            "Navigated forward.".to_string()
        }
        "reload" => {
            let _ = cdp_call(&browser, "Page.reload", json!({})).await;
            "Page reloaded.".to_string()
        }
        _ => format!("Unknown browser action: '{action}'"),
    };

    let short: String = result.chars().take(60).collect();
    ui.write_log(&format!("[browser] {short}"));
    result
}
