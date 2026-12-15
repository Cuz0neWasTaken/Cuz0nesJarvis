pub mod animations;
pub mod app;
pub mod christmas_assets;
pub mod christmas_orb;
pub mod overlays;
pub mod snow_engine;
pub mod theme;

use std::collections::VecDeque;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc,
};

use parking_lot::Mutex;
use tokio::sync::mpsc;

use crate::actions::system_monitor::SysSnapshot;
use crate::memory::config_manager;

#[derive(Debug, Clone)]
pub struct ContentPayload {
    pub title: String,
    pub text: String,
    pub timestamp: String,
}

struct UiShared {
    state: Mutex<String>,
    assistant_name: Mutex<String>,
    muted: AtomicBool,
    speaking: AtomicBool,
    audio_rms_bits: AtomicU32,
    speaking_burst_seq: AtomicU32,
    logs: Mutex<VecDeque<String>>,
    content: Mutex<Option<ContentPayload>>,
    content_seq: AtomicU32,
    current_file: Mutex<Option<String>>,
    needs_setup: AtomicBool,
    lock_in_mode: AtomicBool,
    phone_connected: AtomicBool,
    camera_jpeg: Mutex<Option<Vec<u8>>>,
    camera_active: AtomicBool,
    camera_seq: AtomicU32,
    metrics: Mutex<SysSnapshot>,
    text_tx: mpsc::UnboundedSender<String>,
    interrupt_tx: mpsc::UnboundedSender<()>,
}

#[derive(Clone)]
pub struct UiBridge {
    inner: Arc<UiShared>,
}

impl UiBridge {
    pub fn new(
        text_tx: mpsc::UnboundedSender<String>,
        interrupt_tx: mpsc::UnboundedSender<()>,
    ) -> Self {
        Self {
            inner: Arc::new(UiShared {
                state: Mutex::new("INITIALISING".to_string()),
                assistant_name: Mutex::new(config_manager::get_assistant_name()),
                muted: AtomicBool::new(false),
                speaking: AtomicBool::new(false),
                audio_rms_bits: AtomicU32::new(0.0f32.to_bits()),
                speaking_burst_seq: AtomicU32::new(0),
                logs: Mutex::new(VecDeque::with_capacity(200)),
                content: Mutex::new(None),
                content_seq: AtomicU32::new(0),
                current_file: Mutex::new(None),
                needs_setup: AtomicBool::new(!config_manager::is_configured()),
                lock_in_mode: AtomicBool::new(false),
                phone_connected: AtomicBool::new(false),
                camera_jpeg: Mutex::new(None),
                camera_active: AtomicBool::new(false),
                camera_seq: AtomicU32::new(0),
                metrics: Mutex::new(SysSnapshot::default()),
                text_tx,
                interrupt_tx,
            }),
        }
    }

    pub fn set_state(&self, s: &str) {
        *self.inner.state.lock() = s.to_uppercase();
    }

    pub fn state(&self) -> String {
        self.inner.state.lock().clone()
    }

    pub fn assistant_name(&self) -> String {
        self.inner.assistant_name.lock().clone()
    }

    pub fn set_assistant_name(&self, name: &str) {
        *self.inner.assistant_name.lock() = name.trim().to_string();
    }

    pub fn is_muted(&self) -> bool {
        self.inner.muted.load(Ordering::Relaxed)
    }

    pub fn set_muted(&self, m: bool) {
        self.inner.muted.store(m, Ordering::Relaxed);
        if m {
            self.set_state("MUTED");
        } else if !self.is_speaking() {
            self.set_state("LISTENING");
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.inner.speaking.load(Ordering::Relaxed)
    }

    pub fn set_speaking(&self, s: bool) {
        let prev = self.inner.speaking.swap(s, Ordering::Relaxed);
        if s && !prev {
            self.inner.speaking_burst_seq.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn speaking_burst_seq(&self) -> u32 {
        self.inner.speaking_burst_seq.load(Ordering::Relaxed)
    }

    pub fn set_audio_level(&self, rms: f32, playing: bool) {
        self.inner.audio_rms_bits.store(rms.to_bits(), Ordering::Relaxed);
        if playing {
            self.set_speaking(true);
        }
    }

    pub fn audio_rms(&self) -> f32 {
        f32::from_bits(self.inner.audio_rms_bits.load(Ordering::Relaxed))
    }

    pub fn write_log(&self, line: &str) {
        let mut logs = self.inner.logs.lock();
        logs.push_back(line.to_string());
        while logs.len() > 200 {
            logs.pop_front();
        }
    }

    pub fn logs_snapshot(&self) -> Vec<String> {
        self.inner.logs.lock().iter().cloned().collect()
    }

    pub fn show_content(&self, title: &str, text: &str) {
        let ts = chrono::Local::now().format("%H:%M:%S").to_string();
        *self.inner.content.lock() = Some(ContentPayload {
            title: title.to_uppercase().chars().take(48).collect(),
            text: text.to_string(),
            timestamp: ts,
        });
        self.inner.content_seq.fetch_add(1, Ordering::Relaxed);
    }

    pub fn content_snapshot(&self) -> (u32, Option<ContentPayload>) {
        (
            self.inner.content_seq.load(Ordering::Relaxed),
            self.inner.content.lock().clone(),
        )
    }

    pub fn current_file(&self) -> Option<String> {
        self.inner.current_file.lock().clone()
    }

    pub fn set_current_file(&self, path: Option<String>) {
        *self.inner.current_file.lock() = path;
    }

    pub fn request_setup(&self) {
        self.inner.needs_setup.store(true, Ordering::Relaxed);
    }

    pub fn needs_setup(&self) -> bool {
        self.inner.needs_setup.load(Ordering::Relaxed)
    }

    pub fn clear_setup(&self) {
        self.inner.needs_setup.store(false, Ordering::Relaxed);
    }

    pub fn is_lock_in_mode(&self) -> bool {
        self.inner.lock_in_mode.load(Ordering::Relaxed)
    }

    pub fn set_lock_in_mode(&self, enabled: bool) {
        self.inner.lock_in_mode.store(enabled, Ordering::Relaxed);
    }

    pub fn notify_phone_connected(&self) {
        self.inner.phone_connected.store(true, Ordering::Relaxed);
        self.write_log("SYS: Phone connected via Remote Dashboard.");
    }

    pub fn take_phone_connected(&self) -> bool {
        self.inner.phone_connected.swap(false, Ordering::Relaxed)
    }

    pub fn show_camera_frame(&self, jpeg: Vec<u8>) {
        *self.inner.camera_jpeg.lock() = Some(jpeg);
        self.inner.camera_seq.fetch_add(1, Ordering::Relaxed);
        self.inner.camera_active.store(true, Ordering::Relaxed);
    }

    pub fn stop_camera_stream(&self) {
        self.inner.camera_active.store(false, Ordering::Relaxed);
        *self.inner.camera_jpeg.lock() = None;
    }

    pub fn camera_state(&self) -> (bool, Option<Vec<u8>>) {
        (
            self.inner.camera_active.load(Ordering::Relaxed),
            self.inner.camera_jpeg.lock().clone(),
        )
    }

    pub fn take_camera_frame_if_newer(&self, last_seq: &mut u32) -> (bool, Option<Vec<u8>>) {
        let active = self.inner.camera_active.load(Ordering::Relaxed);
        if !active {
            return (false, None);
        }
        let seq = self.inner.camera_seq.load(Ordering::Relaxed);
        if seq != *last_seq {
            *last_seq = seq;
            (true, self.inner.camera_jpeg.lock().clone())
        } else {
            (true, None)
        }
    }

    pub fn update_metrics(&self, snap: SysSnapshot) {
        *self.inner.metrics.lock() = snap;
    }

    pub fn metrics(&self) -> SysSnapshot {
        self.inner.metrics.lock().clone()
    }

    pub fn send_text_command(&self, text: String) {
        let _ = self.inner.text_tx.send(text);
    }

    pub fn trigger_interrupt(&self) {
        let _ = self.inner.interrupt_tx.send(());
    }
}
