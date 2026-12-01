//! Streaming resampler: any device rate → 16 kHz mono f32 using rubato's FFT resampler.

use super::TARGET_SAMPLE_RATE;
use anyhow::{anyhow, Result};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

const CHUNK: usize = 1024;

pub struct StreamResampler {
    inner: Option<Fft<f32>>,
    pending: Vec<f32>,
    input_rate: u32,
}

impl StreamResampler {
    pub fn new(input_rate: u32) -> Result<Self> {
        let inner = if input_rate == TARGET_SAMPLE_RATE {
            None
        } else {
            Some(
                Fft::<f32>::new(
                    input_rate as usize,
                    TARGET_SAMPLE_RATE as usize,
                    CHUNK,
                    1,
                    FixedSync::Input,
                )
                .map_err(|e| anyhow!("failed to create resampler: {e}"))?,
            )
        };
        Ok(Self {
            inner,
            pending: Vec::with_capacity(CHUNK * 4),
            input_rate,
        })
    }

    /// Push mono samples at the input rate, get back whatever 16 kHz output is ready.
    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        let Some(resampler) = self.inner.as_mut() else {
            return input.to_vec();
        };
        self.pending.extend_from_slice(input);
        let mut out = Vec::new();
        loop {
            let need = resampler.input_frames_next();
            if self.pending.len() < need {
                break;
            }
            let block: Vec<f32> = self.pending.drain(..need).collect();
            if let Ok(adapter) = InterleavedSlice::new(&block, 1, need) {
                if let Ok(res) = resampler.process(&adapter, None) {
                    out.extend(res.take_data());
                }
            }
        }
        out
    }

    /// Flush the tail at the end of a recording (zero-padded).
    pub fn flush(&mut self) -> Vec<f32> {
        let Some(resampler) = self.inner.as_ref() else {
            return std::mem::take(&mut self.pending);
        };
        if self.pending.is_empty() {
            return Vec::new();
        }
        let need = resampler.input_frames_next();
        let pad = need.saturating_sub(self.pending.len());
        let real = self.pending.len();
        let zeros = vec![0.0; pad];
        let mut out = self.push(&zeros);
        // Keep only the part that corresponds to real input.
        let keep = (real as u64 * TARGET_SAMPLE_RATE as u64 / self.input_rate as u64) as usize;
        out.truncate(keep.min(out.len()));
        out
    }
}

/// Downmix interleaved frames to mono.
pub fn downmix(data: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return data.to_vec();
    }
    data.chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect()
}
