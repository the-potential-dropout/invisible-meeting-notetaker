//! Dual-channel audio pipeline.
//!
//! ```text
//!  mic (cpal) ───────────────► raw mono f32 @ device rate ─┐
//!                                                          ├─► processor thread (per channel)
//!  system audio (WASAPI loopback / ScreenCaptureKit /      │     ├─ resample → 16 kHz mono f32 (rubato FFT)
//!                PulseAudio-PipeWire monitor) ─────────────┘     ├─ write 16 kHz WAV (for the final pass)
//!                                                                ├─ update level meter
//!                                                                └─ VAD chunker → 2–10 s speech chunks
//!                                                                         │
//!                                                                         ▼
//!                                                   transcription worker (whisper.cpp, one state)
//! ```
//!
//! Channel 1 is always the microphone (`[Me]`), channel 2 is system audio (`[Others]`),
//! so whisper never needs ML diarization to tell the two sides apart.

pub mod capture;
pub mod resample;
pub mod vad;

use serde::{Deserialize, Serialize};

/// Whisper's native input format: 16 kHz mono f32.
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Channel {
    /// Microphone: the local user.
    Me,
    /// System audio: everyone else on the call.
    Others,
}

impl Channel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Channel::Me => "me",
            Channel::Others => "others",
        }
    }

    pub fn wav_name(&self) -> &'static str {
        match self {
            Channel::Me => "mic.wav",
            Channel::Others => "system.wav",
        }
    }
}

/// A chunk of 16 kHz speech ready for whisper.
#[derive(Debug, Clone)]
pub struct SpeechChunk {
    pub channel: Channel,
    /// Offset of the first sample from the start of the recording, in 16 kHz samples.
    pub start_sample: u64,
    pub samples: Vec<f32>,
}

impl SpeechChunk {
    pub fn start_ms(&self) -> i64 {
        (self.start_sample * 1000 / TARGET_SAMPLE_RATE as u64) as i64
    }
}

/// Root-mean-square level of a block of samples.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len() as f32).sqrt()
}
