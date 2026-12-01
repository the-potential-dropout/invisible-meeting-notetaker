//! Lightweight energy-based voice activity detection + chunker.
//!
//! Splits a 16 kHz stream into speech chunks for live captions:
//! - cuts at natural pauses once a chunk is long enough (so words are not split),
//! - forces a cut at the quietest point before `MAX_CHUNK_S` so captions stay near-real-time,
//! - drops pure silence entirely (silence is the #1 cause of whisper hallucinations
//!   like "Thank you." / "Thanks for watching!").
//!
//! The noise floor adapts per channel, so a noisy mic and a clean loopback both work.

use super::{rms, Channel, SpeechChunk, TARGET_SAMPLE_RATE};

const FRAME: usize = (TARGET_SAMPLE_RATE as usize) * 30 / 1000; // 30 ms
pub const LIVE_MIN_CHUNK_S: f32 = 5.0;
pub const LIVE_MAX_CHUNK_S: f32 = 10.0;
const SHORT_UTTERANCE_S: f32 = 1.2;
const PAUSE_S: f32 = 0.6;
const LONG_PAUSE_S: f32 = 1.2;
const PRE_ROLL_S: f32 = 0.3;
const ABS_MIN_RMS: f32 = 0.0025;

pub struct VadChunker {
    channel: Channel,
    buf: Vec<f32>,
    frame_rms: Vec<f32>,
    frame_speech: Vec<bool>,
    partial: Vec<f32>,
    /// Absolute sample index of `buf[0]`.
    buf_start: u64,
    /// Absolute sample index of the next sample that will be pushed.
    cursor: u64,
    noise_floor: f32,
    silence_run: usize,
    has_speech: bool,
    min_chunk_s: f32,
    max_chunk_s: f32,
}

fn frames(secs: f32) -> usize {
    (secs * 1000.0 / 30.0) as usize
}

impl VadChunker {
    /// Live-caption chunking: 5–10 s.
    pub fn new(channel: Channel) -> Self {
        Self::with_limits(channel, LIVE_MIN_CHUNK_S, LIVE_MAX_CHUNK_S)
    }

    pub fn with_limits(channel: Channel, min_chunk_s: f32, max_chunk_s: f32) -> Self {
        Self {
            min_chunk_s,
            max_chunk_s,
            channel,
            buf: Vec::new(),
            frame_rms: Vec::new(),
            frame_speech: Vec::new(),
            partial: Vec::new(),
            buf_start: 0,
            cursor: 0,
            noise_floor: 0.005,
            silence_run: 0,
            has_speech: false,
        }
    }

    pub fn push(&mut self, samples: &[f32]) -> Vec<SpeechChunk> {
        let mut out = Vec::new();
        self.partial.extend_from_slice(samples);
        while self.partial.len() >= FRAME {
            let frame: Vec<f32> = self.partial.drain(..FRAME).collect();
            if let Some(chunk) = self.push_frame(&frame) {
                out.push(chunk);
            }
        }
        out
    }

    fn push_frame(&mut self, frame: &[f32]) -> Option<SpeechChunk> {
        let level = rms(frame);
        // Adaptive noise floor: fall fast, rise slowly.
        if level < self.noise_floor {
            self.noise_floor = self.noise_floor * 0.9 + level * 0.1;
        } else {
            self.noise_floor *= 1.002;
        }
        self.noise_floor = self.noise_floor.clamp(0.0005, 0.05);
        let speech = level > (self.noise_floor * 3.0).max(ABS_MIN_RMS);

        if self.buf.is_empty() {
            self.buf_start = self.cursor;
        }
        self.buf.extend_from_slice(frame);
        self.frame_rms.push(level);
        self.frame_speech.push(speech);
        self.cursor += frame.len() as u64;

        if speech {
            self.has_speech = true;
            self.silence_run = 0;
        } else {
            self.silence_run += 1;
        }

        let n = self.frame_rms.len();

        if !self.has_speech {
            // Only silence so far: keep a short pre-roll and discard the rest.
            let keep = frames(PRE_ROLL_S);
            if n > keep * 2 {
                self.trim_front(n - keep);
            }
            return None;
        }

        let len_s = n as f32 * 0.03;
        let pause = self.silence_run >= frames(PAUSE_S);
        let long_pause = self.silence_run >= frames(LONG_PAUSE_S);

        if (len_s >= self.min_chunk_s && pause) || (len_s >= SHORT_UTTERANCE_S && long_pause) {
            // Cut in the middle of the pause, keeping a little trailing silence.
            let cut = n - self.silence_run / 2;
            return self.emit(cut);
        }
        if len_s >= self.max_chunk_s {
            // Force a cut at the quietest frame in the last 3 s.
            let window = frames(3.0).min(n - 1);
            let start = n - window;
            let (rel, _) = self.frame_rms[start..]
                .iter()
                .enumerate()
                .fold((0, f32::MAX), |acc, (i, &v)| if v < acc.1 { (i, v) } else { acc });
            return self.emit(start + rel + 1);
        }
        None
    }

    /// Emit frames [0, cut) as a chunk, keep the rest buffered.
    fn emit(&mut self, cut_frames: usize) -> Option<SpeechChunk> {
        let cut_samples = (cut_frames * FRAME).min(self.buf.len());
        let samples: Vec<f32> = self.buf.drain(..cut_samples).collect();
        let speech_frames = self.frame_speech[..cut_frames].iter().filter(|s| **s).count();
        self.frame_rms.drain(..cut_frames);
        self.frame_speech.drain(..cut_frames);
        let start = self.buf_start;
        self.buf_start += cut_samples as u64;
        self.has_speech = self.frame_speech.iter().any(|s| *s);
        if !self.has_speech {
            self.silence_run = self.frame_speech.len();
        }
        // Require at least ~150 ms of actual speech.
        if speech_frames < 5 {
            return None;
        }
        Some(SpeechChunk {
            channel: self.channel,
            start_sample: start,
            samples,
        })
    }

    fn trim_front(&mut self, n_frames: usize) {
        let n_samples = (n_frames * FRAME).min(self.buf.len());
        self.buf.drain(..n_samples);
        self.frame_rms.drain(..n_frames);
        self.frame_speech.drain(..n_frames);
        self.buf_start += n_samples as u64;
    }

    /// Flush whatever is left at the end of the recording.
    pub fn flush(&mut self) -> Option<SpeechChunk> {
        let rest = std::mem::take(&mut self.partial);
        if !rest.is_empty() {
            let _ = self.push_frame(&rest);
        }
        if !self.has_speech {
            return None;
        }
        let n = self.frame_rms.len();
        self.emit(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f32, amp: f32) -> Vec<f32> {
        let n = (secs * TARGET_SAMPLE_RATE as f32) as usize;
        (0..n)
            .map(|i| (i as f32 * 0.07).sin() * amp)
            .collect()
    }

    #[test]
    fn silence_produces_nothing() {
        let mut v = VadChunker::new(Channel::Me);
        assert!(v.push(&vec![0.0; 16_000 * 30]).is_empty());
        assert!(v.flush().is_none());
    }

    #[test]
    fn speech_then_pause_is_cut() {
        let mut v = VadChunker::new(Channel::Me);
        let mut audio = vec![0.0; 16_000];
        audio.extend(tone(6.0, 0.2));
        audio.extend(vec![0.0; 16_000 * 2]);
        let chunks = v.push(&audio);
        assert_eq!(chunks.len(), 1);
        let c = &chunks[0];
        // Starts near the 1 s mark (with pre-roll), lasts ~6 s.
        assert!(c.start_ms() >= 500 && c.start_ms() <= 1000, "{}", c.start_ms());
        let dur = c.samples.len() as f32 / 16_000.0;
        assert!(dur > 6.0 && dur < 7.5, "{dur}");
    }

    #[test]
    fn long_speech_is_force_split() {
        let mut v = VadChunker::new(Channel::Others);
        let chunks = v.push(&tone(25.0, 0.2));
        assert!(chunks.len() >= 2);
        for c in &chunks {
            assert!(c.samples.len() as f32 / 16_000.0 <= LIVE_MAX_CHUNK_S + 0.1);
        }
        let tail = v.flush().unwrap();
        let total: usize = chunks.iter().map(|c| c.samples.len()).sum::<usize>() + tail.samples.len();
        assert!(total as f32 / 16_000.0 > 24.5);
    }
}
