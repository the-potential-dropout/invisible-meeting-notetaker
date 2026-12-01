//! Local transcription with whisper.cpp (`whisper-rs`).
//!
//! Two passes:
//! 1. **Live** – VAD chunks (2–10 s) are transcribed as they arrive, greedy decoding with
//!    temperature fallback, each channel conditioned on its own recent text + your vocabulary.
//! 2. **Final** – when the meeting ends, the full 16 kHz recording of each channel is cut into
//!    longer speech windows (up to ~28 s) and re-transcribed with beam search, each window
//!    conditioned on the previous one. The final transcript replaces the live one.
//!
//! Both passes filter common whisper hallucinations and (optionally) drop mic segments that
//! are only your speakers bleeding into your microphone.

use crate::audio::{rms, Channel, SpeechChunk, TARGET_SAMPLE_RATE};
use crate::db::Db;
use anyhow::{anyhow, Result};
use crossbeam_channel::Receiver;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

pub struct Engine {
    ctx: WhisperContext,
    pub model_id: String,
}

impl Engine {
    pub fn load(path: &Path, model_id: &str) -> Result<Self> {
        let mut params = WhisperContextParameters::default();
        params.use_gpu(hardware().gpu);
        let ctx = WhisperContext::new_with_params(
            path.to_str().ok_or_else(|| anyhow!("model path is not valid UTF-8"))?,
            params,
        )
        .map_err(|e| anyhow!("failed to load whisper model: {e}"))?;
        Ok(Self { ctx, model_id: model_id.into() })
    }

    pub fn new_state(&self) -> Result<WhisperState> {
        self.ctx
            .create_state()
            .map_err(|e| anyhow!("failed to create whisper state: {e}"))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Hardware {
    pub backend: String,
    pub gpu: bool,
    pub threads: i32,
    pub system_info: String,
}

pub fn hardware() -> Hardware {
    let (backend, gpu) = if cfg!(target_os = "macos") {
        ("Metal GPU", true)
    } else if cfg!(feature = "cuda") {
        ("CUDA GPU", true)
    } else if cfg!(feature = "vulkan") {
        ("Vulkan GPU", true)
    } else {
        ("CPU", false)
    };
    Hardware {
        backend: backend.into(),
        gpu,
        threads: (num_cpus::get_physical().max(1) as i32).clamp(1, 8),
        system_info: whisper_rs::print_system_info().to_string(),
    }
}

#[derive(Debug, Clone)]
pub struct Opts {
    pub language: String,
    pub vocabulary: String,
    pub threads: i32,
    pub remove_echo: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RawSeg {
    pub channel: Channel,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

fn base_params<'a, 'b>(strategy: SamplingStrategy, opts: &'a Opts) -> FullParams<'a, 'b> {
    let mut p = FullParams::new(strategy);
    p.set_n_threads(opts.threads);
    p.set_language(Some(opts.language.as_str()));
    p.set_translate(false);
    p.set_print_special(false);
    p.set_print_progress(false);
    p.set_print_realtime(false);
    p.set_print_timestamps(false);
    p.set_suppress_blank(true);
    p.set_suppress_nst(true);
    // Temperature fallback: retry a window at higher temperature when decoding looks degenerate.
    p.set_temperature(0.0);
    p.set_temperature_inc(0.2);
    p.set_entropy_thold(2.4);
    p.set_logprob_thold(-1.0);
    p.set_no_speech_thold(0.6);
    p
}

fn collect(state: &WhisperState, channel: Channel, offset_ms: i64, chunk_rms: f32) -> Vec<RawSeg> {
    let mut out = Vec::new();
    for seg in state.as_iter() {
        let Ok(text) = seg.to_str_lossy() else { continue };
        let nsp = seg.no_speech_probability();
        if let Some(text) = clean_text(&text, nsp, chunk_rms) {
            out.push(RawSeg {
                channel,
                start_ms: offset_ms + seg.start_timestamp() * 10,
                end_ms: offset_ms + seg.end_timestamp() * 10,
                text,
            });
        }
    }
    out
}

fn prompt_for(vocabulary: &str, recent: &str) -> String {
    let vocab = vocabulary.trim();
    let mut p = String::new();
    if !vocab.is_empty() {
        p.push_str("Glossary: ");
        p.push_str(vocab);
        p.push_str(". ");
    }
    // Last ~200 chars of this speaker's text keeps casing, names and style consistent.
    let tail: String = recent.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect();
    p.push_str(tail.trim());
    p
}

/// Live pass: transcribe one VAD chunk.
pub fn transcribe_chunk(state: &mut WhisperState, chunk: &SpeechChunk, recent: &str, opts: &Opts) -> Vec<RawSeg> {
    let mut samples = chunk.samples.clone();
    // whisper.cpp rejects inputs shorter than 1 s; pad with silence.
    let min = TARGET_SAMPLE_RATE as usize * 11 / 10;
    if samples.len() < min {
        samples.resize(min, 0.0);
    }
    let prompt = prompt_for(&opts.vocabulary, recent);
    let mut p = base_params(SamplingStrategy::Greedy { best_of: 5 }, opts);
    p.set_no_context(true);
    if !prompt.is_empty() {
        p.set_initial_prompt(&prompt);
    }
    if let Err(e) = state.full(p, &samples) {
        log::warn!("whisper live chunk failed: {e}");
        return Vec::new();
    }
    collect(state, chunk.channel, chunk.start_ms(), rms(&chunk.samples))
}

/// Final pass: re-transcribe a whole channel recording.
///
/// Whisper's own timestamps drift badly over long audio with silence (a speaker starting at
/// 20 s can be stamped 0 s), so the recording is first cut into speech windows of up to ~28 s
/// at natural pauses by our VAD. Each window is decoded with beam search, conditioned on the
/// previous window's text, and its timestamps are anchored to the window's real position.
pub fn transcribe_full(
    engine: &Engine,
    samples: &[f32],
    channel: Channel,
    opts: &Opts,
    beam_size: i32,
    mut on_progress: impl FnMut(f32),
) -> Result<Vec<RawSeg>> {
    let mut vad = crate::audio::vad::VadChunker::with_limits(channel, 15.0, 28.0);
    let mut windows = Vec::new();
    for block in samples.chunks(TARGET_SAMPLE_RATE as usize) {
        windows.extend(vad.push(block));
    }
    windows.extend(vad.flush());

    let mut state = engine.new_state()?;
    let mut out: Vec<RawSeg> = Vec::new();
    let mut context = String::new();
    let total: usize = windows.iter().map(|w| w.samples.len()).sum::<usize>().max(1);
    let mut done = 0usize;
    for win in &windows {
        let mut audio = win.samples.clone();
        let min = TARGET_SAMPLE_RATE as usize * 11 / 10;
        if audio.len() < min {
            audio.resize(min, 0.0);
        }
        let strategy = if beam_size > 1 {
            SamplingStrategy::BeamSearch { beam_size, patience: -1.0 }
        } else {
            SamplingStrategy::Greedy { best_of: 5 }
        };
        let mut p = base_params(strategy, opts);
        p.set_no_context(true);
        let prompt = prompt_for(&opts.vocabulary, &context);
        if !prompt.is_empty() {
            p.set_initial_prompt(&prompt);
        }
        state
            .full(p, &audio)
            .map_err(|e| anyhow!("whisper final pass failed: {e}"))?;
        let end_limit = win.start_ms() + (win.samples.len() as i64 * 1000 / TARGET_SAMPLE_RATE as i64);
        for mut seg in collect(&state, channel, win.start_ms(), rms(&win.samples)) {
            seg.end_ms = seg.end_ms.min(end_limit).max(seg.start_ms);
            context.push(' ');
            context.push_str(&seg.text);
            out.push(seg);
        }
        if context.len() > 2000 {
            let cut = context.len() - 1000;
            let cut = (cut..context.len()).find(|i| context.is_char_boundary(*i)).unwrap_or(0);
            context.drain(..cut);
        }
        done += win.samples.len();
        on_progress(done as f32 / total as f32);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Quality filters
// ---------------------------------------------------------------------------------------------

/// Phrases whisper produces from silence/noise (YouTube subtitle artefacts).
const HALLUCINATIONS: &[&str] = &[
    "thank you",
    "thank you.",
    "thanks for watching",
    "thank you for watching",
    "thanks for watching!",
    "please subscribe",
    "like and subscribe",
    "you",
    "bye",
    "bye.",
    "so",
    "okay",
    "subtitles by the amara.org community",
    "transcription by castingwords",
    "i'm going to go ahead and do that",
];

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '\'')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Remove non-speech annotations like "[BLANK_AUDIO]", "(music)", "♪".
fn strip_annotations(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '*' => {}
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            '♪' | '♫' => {}
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Collapse runaway repetition loops ("no no no no no no …").
fn collapse_repeats(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    for n in 1..=4 {
        if words.len() < n * 5 {
            continue;
        }
        let mut i = 0;
        let mut out: Vec<&str> = Vec::new();
        while i < words.len() {
            if i + n <= words.len() {
                let gram = &words[i..i + n];
                let mut reps = 1;
                while i + (reps + 1) * n <= words.len()
                    && words[i + reps * n..i + (reps + 1) * n]
                        .iter()
                        .zip(gram)
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
                {
                    reps += 1;
                }
                if reps >= 4 {
                    out.extend_from_slice(gram);
                    out.extend_from_slice(gram);
                    i += reps * n;
                    continue;
                }
            }
            out.push(words[i]);
            i += 1;
        }
        if out.len() < words.len() {
            return out.join(" ");
        }
    }
    s.to_string()
}

pub fn clean_text(raw: &str, no_speech_prob: f32, chunk_rms: f32) -> Option<String> {
    let text = collapse_repeats(&strip_annotations(raw.trim()));
    let norm = normalize(&text);
    if norm.is_empty() {
        return None;
    }
    if no_speech_prob > 0.85 {
        return None;
    }
    if norm.contains("amara") || norm.contains("castingwords") {
        return None;
    }
    let is_stock = HALLUCINATIONS.iter().any(|h| normalize(h) == norm);
    if is_stock && (no_speech_prob > 0.15 || chunk_rms < 0.01) {
        return None;
    }
    Some(text)
}

fn similarity(a: &str, b: &str) -> f32 {
    let wa: std::collections::HashSet<String> = normalize(a).split(' ').map(String::from).collect();
    let wb: std::collections::HashSet<String> = normalize(b).split(' ').map(String::from).collect();
    if wa.is_empty() || wb.is_empty() {
        return 0.0;
    }
    let inter = wa.intersection(&wb).count() as f32;
    // Containment rather than Jaccard: the echo is usually a partial copy.
    inter / wa.len().min(wb.len()) as f32
}

/// True when a mic segment is most likely the other side leaking from speakers into the mic.
pub fn is_echo(me: &RawSeg, other: &RawSeg) -> bool {
    let overlap = me.start_ms < other.end_ms + 1500 && other.start_ms < me.end_ms + 1500;
    let words = normalize(&me.text).split(' ').count();
    overlap && words >= 2 && similarity(&me.text, &other.text) >= 0.6
}

pub fn remove_echo(segs: Vec<RawSeg>) -> Vec<RawSeg> {
    let others: Vec<RawSeg> = segs.iter().filter(|s| s.channel == Channel::Others).cloned().collect();
    segs.into_iter()
        .filter(|s| s.channel == Channel::Others || !others.iter().any(|o| is_echo(s, o)))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Live worker
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Serialize)]
struct SegmentEvent<'a> {
    meeting_id: &'a str,
    segment: &'a crate::db::Segment,
}

#[derive(Clone, Serialize)]
struct RemovedEvent<'a> {
    meeting_id: &'a str,
    id: i64,
}

#[derive(Clone, Serialize)]
struct LagEvent {
    queued: usize,
}

pub fn spawn_live_worker(
    app: AppHandle,
    db: Arc<Db>,
    engine: Arc<Engine>,
    meeting_id: String,
    opts: Opts,
    time_offset_ms: i64,
    rx: Receiver<SpeechChunk>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("whisper-live".into())
        .spawn(move || {
            let mut state = match engine.new_state() {
                Ok(s) => s,
                Err(e) => {
                    log::error!("{e}");
                    return;
                }
            };
            let mut recent_text: HashMap<Channel, String> = HashMap::new();
            // (db id, segment) for echo matching, last ~60 s.
            let mut recent: VecDeque<(i64, RawSeg)> = VecDeque::new();
            while let Ok(chunk) = rx.recv() {
                let _ = app.emit("transcription-lag", LagEvent { queued: rx.len() });
                let ctx = recent_text.get(&chunk.channel).cloned().unwrap_or_default();
                let segs = transcribe_chunk(&mut state, &chunk, &ctx, &opts);
                for mut seg in segs {
                    seg.start_ms += time_offset_ms;
                    seg.end_ms += time_offset_ms;
                    if opts.remove_echo {
                        if seg.channel == Channel::Me
                            && recent.iter().any(|(_, o)| o.channel == Channel::Others && is_echo(&seg, o))
                        {
                            continue;
                        }
                        if seg.channel == Channel::Others {
                            let echoes: Vec<i64> = recent
                                .iter()
                                .filter(|(_, m)| m.channel == Channel::Me && is_echo(m, &seg))
                                .map(|(id, _)| *id)
                                .collect();
                            for id in echoes {
                                let _ = db.delete_segment(id);
                                recent.retain(|(rid, _)| *rid != id);
                                let _ = app.emit(
                                    "transcript-segment-removed",
                                    RemovedEvent { meeting_id: &meeting_id, id },
                                );
                            }
                        }
                    }
                    let entry = recent_text.entry(seg.channel).or_default();
                    entry.push(' ');
                    entry.push_str(&seg.text);
                    if entry.len() > 2000 {
                        let cut = entry.len() - 1000;
                        let cut = (cut..entry.len()).find(|i| entry.is_char_boundary(*i)).unwrap_or(0);
                        entry.drain(..cut);
                    }
                    match db.insert_segment(&meeting_id, seg.channel.as_str(), seg.start_ms, seg.end_ms, &seg.text, "live") {
                        Ok(row) => {
                            let _ = app.emit(
                                "transcript-segment",
                                SegmentEvent { meeting_id: &meeting_id, segment: &row },
                            );
                            recent.push_back((row.id, seg));
                        }
                        Err(e) => log::error!("failed to store segment: {e}"),
                    }
                }
                if let Some((_, last)) = recent.back() {
                    let horizon = last.end_ms - 60_000;
                    while recent.front().map(|(_, s)| s.end_ms < horizon).unwrap_or(false) {
                        recent.pop_front();
                    }
                }
            }
            let _ = app.emit("transcription-lag", LagEvent { queued: 0 });
        })
        .expect("failed to spawn whisper thread")
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    Ok(match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().filter_map(|s| s.ok()).collect(),
        hound::SampleFormat::Int => {
            let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().filter_map(|s| s.ok()).map(|s| s as f32 / scale).collect()
        }
    })
}

/// Run the high-accuracy pass over a meeting's saved audio and replace the live transcript.
pub fn run_final_pass(
    app: &AppHandle,
    db: &Db,
    engine: &Engine,
    meeting_id: &str,
    audio_dir: &Path,
    opts: &Opts,
    beam_size: i32,
    from_ms: i64,
    to_ms: Option<i64>,
) -> Result<usize> {
    #[derive(Clone, Serialize)]
    struct ProgressEvent<'a> {
        meeting_id: &'a str,
        progress: f32,
    }
    let channels: Vec<Channel> = [Channel::Me, Channel::Others]
        .into_iter()
        .filter(|c| audio_dir.join(c.wav_name()).exists())
        .collect();
    if channels.is_empty() {
        return Ok(0);
    }
    let mut all = Vec::new();
    for (ci, ch) in channels.iter().enumerate() {
        let samples = read_wav(&audio_dir.join(ch.wav_name()))?;
        let n = channels.len() as f32;
        let segs = transcribe_full(engine, &samples, *ch, opts, beam_size, |p| {
            let _ = app.emit(
                "final-pass-progress",
                ProgressEvent { meeting_id, progress: (ci as f32 + p) / n },
            );
        })?;
        all.extend(segs);
    }
    all.sort_by_key(|s| (s.start_ms, s.channel == Channel::Others));
    if opts.remove_echo {
        all = remove_echo(all);
    }
    if all.is_empty() {
        // Keep the live transcript rather than wiping it.
        return Ok(0);
    }
    let rows: Vec<(String, i64, i64, String)> = all
        .iter()
        .map(|s| (s.channel.as_str().to_string(), s.start_ms + from_ms, s.end_ms + from_ms, s.text.clone()))
        .collect();
    db.replace_segments(meeting_id, from_ms, to_ms, &rows)?;
    Ok(rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_hallucinations() {
        assert_eq!(clean_text(" [BLANK_AUDIO] ", 0.1, 0.1), None);
        assert_eq!(clean_text("Thank you.", 0.5, 0.05), None);
        assert_eq!(clean_text("Thank you.", 0.01, 0.05), Some("Thank you.".into()));
        assert_eq!(clean_text("(music) Let's start.", 0.0, 0.1), Some("Let's start.".into()));
        assert_eq!(clean_text("Subtitles by the Amara.org community", 0.0, 0.2), None);
    }

    #[test]
    fn collapses_loops() {
        let s = collapse_repeats("I think no no no no no no no no we should");
        assert_eq!(s, "I think no no we should");
    }

    #[test]
    fn echo_detection() {
        let other = RawSeg { channel: Channel::Others, start_ms: 1000, end_ms: 4000, text: "Can everyone see my screen right now?".into() };
        let echo = RawSeg { channel: Channel::Me, start_ms: 1200, end_ms: 4100, text: "everyone see my screen right now".into() };
        let mine = RawSeg { channel: Channel::Me, start_ms: 4200, end_ms: 6000, text: "Yes, I can see it.".into() };
        assert!(is_echo(&echo, &other));
        assert!(!is_echo(&mine, &other));
        let kept = remove_echo(vec![other, echo, mine]);
        assert_eq!(kept.len(), 2);
    }
}

/// End-to-end check against a real model and recording. Run with:
/// IMN_TEST_MODEL=ggml-base.en.bin IMN_TEST_WAV=jfk.wav cargo test --lib -- --ignored --nocapture
#[cfg(test)]
mod e2e {
    use super::*;
    use crate::audio::resample::StreamResampler;
    use crate::audio::vad::VadChunker;

    fn load_i16_wav(path: &str) -> Vec<f32> {
        let mut r = hound::WavReader::open(path).unwrap();
        r.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect()
    }

    #[test]
    #[ignore]
    fn real_model_live_and_final_pass() {
        let (Ok(model), Ok(wav)) = (std::env::var("IMN_TEST_MODEL"), std::env::var("IMN_TEST_WAV")) else {
            eprintln!("set IMN_TEST_MODEL and IMN_TEST_WAV");
            return;
        };
        let audio16 = load_i16_wav(&wav);
        // Simulate a 48 kHz device: upsample ×3 then run the real streaming resampler back to 16 kHz.
        let audio48: Vec<f32> = audio16.iter().flat_map(|s| [*s, *s, *s]).collect();
        let mut rs = StreamResampler::new(48_000).unwrap();
        let mut resampled = Vec::new();
        for block in audio48.chunks(480) {
            resampled.extend(rs.push(block));
        }
        resampled.extend(rs.flush());
        let ratio = resampled.len() as f32 / audio16.len() as f32;
        assert!((ratio - 1.0).abs() < 0.02, "resampled length ratio {ratio}");

        // Pad with 2 s of silence on both sides, as in a real call.
        let mut stream = vec![0.0; 320_000]; // 20 s of silence before anyone speaks
        stream.extend(&resampled);
        stream.extend(vec![0.0; 32_000]);

        let engine = Engine::load(Path::new(&model), "test").unwrap();
        let opts = Opts { language: "en".into(), vocabulary: "Americans".into(), threads: 4, remove_echo: true };

        // Live pass through the VAD chunker.
        let mut vad = VadChunker::new(Channel::Others);
        let mut chunks = Vec::new();
        for block in stream.chunks(1600) {
            chunks.extend(vad.push(block));
        }
        chunks.extend(vad.flush());
        assert!(!chunks.is_empty(), "VAD produced no speech chunks");
        let mut state = engine.new_state().unwrap();
        let mut live = String::new();
        for c in &chunks {
            for s in transcribe_chunk(&mut state, c, &live.clone(), &opts) {
                println!("live [{}–{} ms] {}", s.start_ms, s.end_ms, s.text);
                live.push_str(&s.text);
                live.push(' ');
            }
        }

        // Final pass (VAD windows + beam search).
        let fin = transcribe_full(&engine, &stream, Channel::Others, &opts, 5, |_| {}).unwrap();
        for s in &fin {
            println!("final [{}–{} ms] {}", s.start_ms, s.end_ms, s.text);
        }
        let final_text = normalize(&fin.iter().map(|s| s.text.clone()).collect::<Vec<_>>().join(" "));
        assert!(normalize(&live).contains("ask not what your country can do for you"), "live: {live}");
        assert!(final_text.contains("ask not what your country can do for you"), "final: {final_text}");
        // Speech starts ~20.3 s in: timestamps must account for the leading silence .
        assert!(fin[0].start_ms >= 17_000, "first segment at {} ms", fin[0].start_ms);
    }
}
