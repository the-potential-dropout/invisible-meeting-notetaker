//! Recording session: wires capture → resample → WAV + VAD → whisper, and level meters.

use crate::audio::capture::{self, CaptureHandle};
use crate::audio::resample::StreamResampler;
use crate::audio::vad::VadChunker;
use crate::audio::{rms, Channel, SpeechChunk, TARGET_SAMPLE_RATE};
use crate::db::Db;
use crate::transcriber::{self, Engine, Opts};
use anyhow::{anyhow, Result};
use crossbeam_channel::{bounded, unbounded, Receiver, RecvTimeoutError, Sender};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[derive(Default)]
struct Levels {
    me: AtomicU32,
    others: AtomicU32,
}

impl Levels {
    fn set(&self, ch: Channel, v: f32) {
        let slot = match ch {
            Channel::Me => &self.me,
            Channel::Others => &self.others,
        };
        // Keep the max since the last read so short peaks are not missed.
        let prev = f32::from_bits(slot.load(Ordering::Relaxed));
        if v > prev {
            slot.store(v.to_bits(), Ordering::Relaxed);
        }
    }
    fn take(&self, ch: Channel) -> f32 {
        let slot = match ch {
            Channel::Me => &self.me,
            Channel::Others => &self.others,
        };
        f32::from_bits(slot.swap(0f32.to_bits(), Ordering::Relaxed))
    }
}

#[derive(Clone, Serialize)]
pub struct LevelEvent {
    pub me: f32,
    pub others: f32,
    pub elapsed_ms: u64,
    pub paused: bool,
}

#[derive(Clone, Serialize)]
pub struct RecorderStatus {
    pub meeting_id: String,
    pub paused: bool,
    pub elapsed_ms: u64,
    pub mic_device: Option<String>,
    pub system_device: Option<String>,
    pub warnings: Vec<String>,
}

pub struct Recorder {
    pub meeting_id: String,
    pub audio_dir: PathBuf,
    captures: Vec<CaptureHandle>,
    processors: Vec<JoinHandle<()>>,
    worker: Option<JoinHandle<()>>,
    meter: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    started: Instant,
    paused_at: Option<Instant>,
    paused_total: Duration,
    pub mic_device: Option<String>,
    pub system_device: Option<String>,
    pub warnings: Vec<String>,
}

pub struct StartOptions {
    pub meeting_id: String,
    pub audio_dir: PathBuf,
    pub capture_mic: bool,
    pub capture_system: bool,
    pub mic_device: Option<String>,
    pub system_device: Option<String>,
    pub opts: Opts,
    pub time_offset_ms: i64,
}

fn spawn_processor(
    channel: Channel,
    input_rate: u32,
    rx: Receiver<Vec<f32>>,
    wav_path: PathBuf,
    chunks: Sender<SpeechChunk>,
    levels: Arc<Levels>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
) -> Result<JoinHandle<()>> {
    let mut resampler = StreamResampler::new(input_rate)?;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: TARGET_SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(&wav_path, spec)?;
    Ok(std::thread::Builder::new()
        .name(format!("audio-proc-{}", channel.as_str()))
        .spawn(move || {
            let mut vad = VadChunker::new(channel);
            let handle = |samples: Vec<f32>, vad: &mut VadChunker, wav: &mut hound::WavWriter<std::io::BufWriter<std::fs::File>>| {
                for s in &samples {
                    let _ = wav.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16);
                }
                levels.set(channel, rms(&samples));
                for chunk in vad.push(&samples) {
                    let _ = chunks.send(chunk);
                }
            };
            loop {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(raw) => {
                        if paused.load(Ordering::Relaxed) {
                            continue;
                        }
                        let out = resampler.push(&raw);
                        if !out.is_empty() {
                            handle(out, &mut vad, &mut wav);
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                if stop.load(Ordering::Relaxed) && rx.is_empty() {
                    break;
                }
            }
            // Drain anything still queued, then flush.
            while let Ok(raw) = rx.try_recv() {
                let out = resampler.push(&raw);
                handle(out, &mut vad, &mut wav);
            }
            let tail = resampler.flush();
            if !tail.is_empty() {
                handle(tail, &mut vad, &mut wav);
            }
            if let Some(chunk) = vad.flush() {
                let _ = chunks.send(chunk);
            }
            let _ = wav.finalize();
        })?)
}

impl Recorder {
    pub fn start(app: AppHandle, db: Arc<Db>, engine: Arc<Engine>, o: StartOptions) -> Result<Self> {
        std::fs::create_dir_all(&o.audio_dir)?;
        std::fs::write(o.audio_dir.join("offset_ms"), o.time_offset_ms.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let levels = Arc::new(Levels::default());
        let (chunk_tx, chunk_rx) = unbounded::<SpeechChunk>();
        let mut captures = Vec::new();
        let mut processors = Vec::new();
        let mut warnings = Vec::new();
        let mut mic_name = None;
        let mut sys_name = None;

        if o.capture_mic {
            let (tx, rx) = bounded::<Vec<f32>>(512);
            match capture::start_microphone(o.mic_device.clone(), tx) {
                Ok(h) => {
                    processors.push(spawn_processor(
                        Channel::Me, h.sample_rate, rx, o.audio_dir.join(Channel::Me.wav_name()),
                        chunk_tx.clone(), levels.clone(), stop.clone(), paused.clone(),
                    )?);
                    mic_name = Some(h.device_name.clone());
                    captures.push(h);
                }
                Err(e) => warnings.push(format!("Microphone unavailable: {e}")),
            }
        }
        if o.capture_system {
            let (tx, rx) = bounded::<Vec<f32>>(512);
            match capture::start_system_audio(o.system_device.clone(), tx) {
                Ok(h) => {
                    processors.push(spawn_processor(
                        Channel::Others, h.sample_rate, rx, o.audio_dir.join(Channel::Others.wav_name()),
                        chunk_tx.clone(), levels.clone(), stop.clone(), paused.clone(),
                    )?);
                    sys_name = Some(h.device_name.clone());
                    captures.push(h);
                }
                Err(e) => warnings.push(format!("System audio unavailable: {e}")),
            }
        }
        drop(chunk_tx);
        if captures.is_empty() {
            return Err(anyhow!(
                "Could not start any audio source. {}",
                warnings.join(" ")
            ));
        }

        let worker = transcriber::spawn_live_worker(app.clone(), db.clone(), engine, o.meeting_id.clone(), o.opts, o.time_offset_ms, chunk_rx);

        let started = Instant::now();
        let meter = {
            let stop = stop.clone();
            let paused = paused.clone();
            let levels = levels.clone();
            let app = app.clone();
            std::thread::spawn(move || {
                let mut active = Duration::ZERO;
                let mut last = Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(66));
                    let now = Instant::now();
                    let is_paused = paused.load(Ordering::Relaxed);
                    if !is_paused {
                        active += now - last;
                    }
                    last = now;
                    let _ = app.emit(
                        "audio-levels",
                        LevelEvent {
                            me: levels.take(Channel::Me),
                            others: levels.take(Channel::Others),
                            elapsed_ms: active.as_millis() as u64,
                            paused: is_paused,
                        },
                    );
                }
            })
        };

        Ok(Self {
            meeting_id: o.meeting_id,
            audio_dir: o.audio_dir,
            captures,
            processors,
            worker: Some(worker),
            meter: Some(meter),
            stop,
            paused,
            started,
            paused_at: None,
            paused_total: Duration::ZERO,
            mic_device: mic_name,
            system_device: sys_name,
            warnings,
        })
    }

    pub fn set_paused(&mut self, p: bool) {
        if p && self.paused_at.is_none() {
            self.paused_at = Some(Instant::now());
        } else if !p {
            if let Some(t) = self.paused_at.take() {
                self.paused_total += t.elapsed();
            }
        }
        self.paused.store(p, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn elapsed(&self) -> Duration {
        let paused_now = self.paused_at.map(|t| t.elapsed()).unwrap_or_default();
        self.started.elapsed().saturating_sub(self.paused_total + paused_now)
    }

    pub fn status(&self) -> RecorderStatus {
        RecorderStatus {
            meeting_id: self.meeting_id.clone(),
            paused: self.is_paused(),
            elapsed_ms: self.elapsed().as_millis() as u64,
            mic_device: self.mic_device.clone(),
            system_device: self.system_device.clone(),
            warnings: self.warnings.clone(),
        }
    }

    /// Stop capture and wait until every queued chunk has been transcribed.
    /// Blocking: call from a background thread.
    pub fn finish(mut self) -> Duration {
        let elapsed = self.elapsed();
        for c in self.captures.drain(..) {
            c.stop();
        }
        self.stop.store(true, Ordering::Relaxed);
        for p in self.processors.drain(..) {
            let _ = p.join();
        }
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        if let Some(m) = self.meter.take() {
            let _ = m.join();
        }
        elapsed
    }
}
