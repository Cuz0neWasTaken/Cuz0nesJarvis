//! Native cross-platform WASAPI/CoreAudio/ALSA audio I/O via `cpal`.
//!
//! - Mic input: captures from default input device, downmixes to mono,
//!   linearly resamples to 16,000 Hz `i16` PCM chunks (1024 samples = 64 ms).
//! - Speaker output: plays 24,000 Hz mono `i16` PCM chunks resampled smoothly
//!   to the default output device's native sample rate & channel count.
//! - Instant interrupt (`clear_output()`) drains queued speaker PCM immediately
//!   (<20 ms latency) and exposes real-time output RMS energy for smooth orb animation.

use std::collections::VecDeque;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use tokio::sync::mpsc;

pub const SEND_SAMPLE_RATE: u32 = 16_000;
pub const RECEIVE_SAMPLE_RATE: u32 = 24_000;
pub const CHUNK_SAMPLES: usize = 1024;

#[derive(Clone)]
pub struct AudioPlayback {
    queue: Arc<Mutex<VecDeque<f32>>>,
    is_playing: Arc<AtomicBool>,
    rms_bits: Arc<AtomicU32>,
    _keepalive: Arc<Mutex<Option<SendStream>>>,
}

/// Wrapper to hold a `cpal::Stream` across threads safely (we only drop it on shutdown).
struct SendStream(#[allow(dead_code)] Stream);
unsafe impl Send for SendStream {}
unsafe impl Sync for SendStream {}

impl AudioPlayback {
    pub fn start() -> anyhow::Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| anyhow::anyhow!("No audio output device found"))?;
        let supported = device.default_output_config()?;
        let out_rate = supported.sample_rate().0;
        let out_channels = supported.channels() as usize;
        let fmt = supported.sample_format();
        let cfg: StreamConfig = supported.into();

        let queue: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::with_capacity(96_000)));
        let is_playing = Arc::new(AtomicBool::new(false));
        let rms_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));

        let q_cb = queue.clone();
        let play_cb = is_playing.clone();
        let rms_cb = rms_bits.clone();

        let err_fn = |err| eprintln!("[AudioOut] stream error: {err}");

        let stream = match fmt {
            SampleFormat::F32 => {
                let mut frac: f64 = 0.0;
                let mut cur_sample: f32 = 0.0;
                let mut next_sample: f32 = 0.0;
                let step = RECEIVE_SAMPLE_RATE as f64 / out_rate.max(1) as f64;
                device.build_output_stream(
                    &cfg,
                    move |data: &mut [f32], _| {
                        let mut q = q_cb.lock();
                        let mut sum_sq = 0.0f32;
                        let frames = data.len() / out_channels.max(1);
                        let mut had_audio = false;
                        for f in 0..frames {
                            let s = if q.is_empty() && frac >= 1.0 {
                                cur_sample *= 0.9;
                                next_sample = 0.0;
                                cur_sample
                            } else {
                                had_audio = true;
                                while frac >= 1.0 {
                                    frac -= 1.0;
                                    cur_sample = next_sample;
                                    next_sample = q.pop_front().unwrap_or(0.0);
                                }
                                let t = frac as f32;
                                let val = cur_sample + (next_sample - cur_sample) * t;
                                frac += step;
                                val
                            };
                            sum_sq += s * s;
                            for c in 0..out_channels {
                                data[f * out_channels + c] = s;
                            }
                        }
                        let rms = if frames > 0 {
                            (sum_sq / frames as f32).sqrt().min(1.0)
                        } else {
                            0.0
                        };
                        rms_cb.store(rms.to_bits(), Ordering::Relaxed);
                        play_cb.store(had_audio || !q.is_empty(), Ordering::Relaxed);
                    },
                    err_fn,
                    None,
                )?
            }
            SampleFormat::I16 => {
                let mut frac: f64 = 0.0;
                let mut cur_sample: f32 = 0.0;
                let mut next_sample: f32 = 0.0;
                let step = RECEIVE_SAMPLE_RATE as f64 / out_rate.max(1) as f64;
                device.build_output_stream(
                    &cfg,
                    move |data: &mut [i16], _| {
                        let mut q = q_cb.lock();
                        let mut sum_sq = 0.0f32;
                        let frames = data.len() / out_channels.max(1);
                        let mut had_audio = false;
                        for f in 0..frames {
                            let s = if q.is_empty() && frac >= 1.0 {
                                cur_sample *= 0.9;
                                next_sample = 0.0;
                                cur_sample
                            } else {
                                had_audio = true;
                                while frac >= 1.0 {
                                    frac -= 1.0;
                                    cur_sample = next_sample;
                                    next_sample = q.pop_front().unwrap_or(0.0);
                                }
                                let t = frac as f32;
                                let val = cur_sample + (next_sample - cur_sample) * t;
                                frac += step;
                                val
                            };
                            sum_sq += s * s;
                            let v16 = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                            for c in 0..out_channels {
                                data[f * out_channels + c] = v16;
                            }
                        }
                        let rms = if frames > 0 {
                            (sum_sq / frames as f32).sqrt().min(1.0)
                        } else {
                            0.0
                        };
                        rms_cb.store(rms.to_bits(), Ordering::Relaxed);
                        play_cb.store(had_audio || !q.is_empty(), Ordering::Relaxed);
                    },
                    err_fn,
                    None,
                )?
            }
            _ => anyhow::bail!("Unsupported output sample format: {fmt:?}"),
        };

        stream.play()?;
        Ok(Self {
            queue,
            is_playing,
            rms_bits,
            _keepalive: Arc::new(Mutex::new(Some(SendStream(stream)))),
        })
    }

    /// Create a silent dummy playback handle (used in headless/offscreen tests).
    pub fn dummy() -> Self {
        Self {
            queue: Arc::new(Mutex::new(VecDeque::new())),
            is_playing: Arc::new(AtomicBool::new(false)),
            rms_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            _keepalive: Arc::new(Mutex::new(None)),
        }
    }

    /// Enqueue raw little-endian 24 kHz mono `i16` PCM bytes from Gemini Live.
    pub fn push_pcm_i16_le(&self, pcm_bytes: &[u8]) {
        let mut q = self.queue.lock();
        for chunk in pcm_bytes.chunks_exact(2) {
            let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0;
            q.push_back(s);
        }
        self.is_playing.store(true, Ordering::Relaxed);
    }

    /// Immediately discard all queued output audio (for `[ESC]` interrupt).
    pub fn clear(&self) -> usize {
        let mut q = self.queue.lock();
        let n = q.len();
        q.clear();
        self.is_playing.store(false, Ordering::Relaxed);
        self.rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        n
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::Relaxed) || !self.queue.lock().is_empty()
    }

    pub fn rms(&self) -> f32 {
        f32::from_bits(self.rms_bits.load(Ordering::Relaxed))
    }
}

/// Start capturing from the default microphone, resampling to 16 kHz mono `i16` LE PCM
/// chunks sent over `tx` whenever `capture_gate` returns `true`.
pub fn start_mic_capture(
    tx: mpsc::Sender<Vec<u8>>,
    allow_send: Arc<dyn Fn() -> bool + Send + Sync>,
) -> anyhow::Result<Box<dyn Send + Sync>> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow::anyhow!("No microphone input device found"))?;
    let supported = device.default_input_config()?;
    let in_rate = supported.sample_rate().0;
    let in_channels = supported.channels() as usize;
    let fmt = supported.sample_format();
    let cfg: StreamConfig = supported.into();

    let err_fn = |err| eprintln!("[AudioIn] stream error: {err}");
    let step = in_rate as f64 / SEND_SAMPLE_RATE as f64;

    let stream = match fmt {
        SampleFormat::F32 => {
            let mut accum_pos: f64 = 0.0;
            let mut out_buf: Vec<u8> = Vec::with_capacity(CHUNK_SAMPLES * 2);
            device.build_input_stream(
                &cfg,
                move |data: &[f32], _| {
                    if !allow_send() {
                        out_buf.clear();
                        return;
                    }
                    let frames = data.len() / in_channels.max(1);
                    let mut idx = accum_pos;
                    while (idx as usize) < frames {
                        let fi = idx as usize;
                        let mut mono = 0.0f32;
                        for c in 0..in_channels {
                            mono += data[fi * in_channels + c];
                        }
                        mono /= in_channels.max(1) as f32;
                        let s16 = (mono.clamp(-1.0, 1.0) * 32767.0) as i16;
                        out_buf.extend_from_slice(&s16.to_le_bytes());
                        if out_buf.len() >= CHUNK_SAMPLES * 2 {
                            let chunk = std::mem::replace(
                                &mut out_buf,
                                Vec::with_capacity(CHUNK_SAMPLES * 2),
                            );
                            let _ = tx.try_send(chunk);
                        }
                        idx += step;
                    }
                    accum_pos = idx - frames as f64;
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::I16 => {
            let mut accum_pos: f64 = 0.0;
            let mut out_buf: Vec<u8> = Vec::with_capacity(CHUNK_SAMPLES * 2);
            device.build_input_stream(
                &cfg,
                move |data: &[i16], _| {
                    if !allow_send() {
                        out_buf.clear();
                        return;
                    }
                    let frames = data.len() / in_channels.max(1);
                    let mut idx = accum_pos;
                    while (idx as usize) < frames {
                        let fi = idx as usize;
                        let mut mono = 0i32;
                        for c in 0..in_channels {
                            mono += data[fi * in_channels + c] as i32;
                        }
                        let s16 = (mono / in_channels.max(1) as i32).clamp(-32768, 32767) as i16;
                        out_buf.extend_from_slice(&s16.to_le_bytes());
                        if out_buf.len() >= CHUNK_SAMPLES * 2 {
                            let chunk = std::mem::replace(
                                &mut out_buf,
                                Vec::with_capacity(CHUNK_SAMPLES * 2),
                            );
                            let _ = tx.try_send(chunk);
                        }
                        idx += step;
                    }
                    accum_pos = idx - frames as f64;
                },
                err_fn,
                None,
            )?
        }
        _ => anyhow::bail!("Unsupported input sample format: {fmt:?}"),
    };

    stream.play()?;
    Ok(Box::new(SendStream(stream)))
}
