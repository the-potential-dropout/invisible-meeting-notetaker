//! Human-friendly copies of meeting audio.
//!
//! While recording, each channel is written to an internal take folder
//! (`<app data>/audio/<meeting id>/<take>/mic.wav|system.wav`), which the high-accuracy
//! pass and "Re-transcribe" use. When a meeting ends with "Keep audio" on, both channels
//! are mixed into one easy-to-play file in the Recordings folder, named by date and title:
//!
//! ```text
//! Documents/The Potential Dropout Notetaker/Recordings/
//!   2026-12-01 14.05 — Weekly sync.wav
//!   2026-12-01 16.30 — Interview with Priya (part 2).wav
//! ```
//!
//! Renaming a meeting renames its recordings; deleting a meeting deletes them.

use crate::audio::{Channel, TARGET_SAMPLE_RATE};
use crate::db::Meeting;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// Default: Documents/The Potential Dropout Notetaker/Recordings (falls back to the app data folder).
pub fn default_root(documents: Option<PathBuf>, app_dir: &Path) -> PathBuf {
    documents
        .map(|d| d.join("The Potential Dropout Notetaker").join("Recordings"))
        .unwrap_or_else(|| app_dir.join("Recordings"))
}

/// Make a title safe as a file name on Windows, macOS and Linux.
pub fn sanitize(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let mut s = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    s = s.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    if s.chars().count() > 80 {
        s = s.chars().take(80).collect::<String>().trim().to_string();
    }
    s
}

/// "2026-12-01 14.05 — Weekly sync" (default titles like "Meeting · Dec 1, 2:05 PM" become "Meeting").
pub fn base_name(m: &Meeting) -> String {
    let ts = m.started_at.unwrap_or(m.created_at);
    let date = chrono::DateTime::from_timestamp_millis(ts)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H.%M").to_string())
        .unwrap_or_else(|| "recording".into());
    let title = m.title.split(" · ").next().unwrap_or(&m.title);
    let title = sanitize(title);
    if title.is_empty() {
        date
    } else {
        format!("{date} — {title}")
    }
}

fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|i| dir.join(format!("{stem} ({i}).{ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

fn read_channel(take: &Path, ch: Channel) -> Vec<f32> {
    let p = take.join(ch.wav_name());
    if p.exists() {
        crate::transcriber::read_wav(&p).unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// Mix one take's two channels into a single 16-bit WAV in `root`. Returns the new file.
pub fn export_take(root: &Path, m: &Meeting, take: &Path, part: Option<usize>) -> Result<Option<PathBuf>> {
    let me = read_channel(take, Channel::Me);
    let others = read_channel(take, Channel::Others);
    let len = me.len().max(others.len());
    if len < TARGET_SAMPLE_RATE as usize / 2 {
        return Ok(None); // nothing worth keeping
    }
    std::fs::create_dir_all(root)?;
    let mut stem = base_name(m);
    if let Some(n) = part {
        stem.push_str(&format!(" (part {n})"));
    }
    let path = unique(root, &stem, "wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: TARGET_SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec)?;
    // Mix with a soft limiter so both sides are audible without clipping.
    for i in 0..len {
        let s = me.get(i).copied().unwrap_or(0.0) + others.get(i).copied().unwrap_or(0.0);
        let s = s.tanh();
        w.write_sample((s * i16::MAX as f32) as i16)?;
    }
    w.finalize()?;
    Ok(Some(path))
}

/// Rename a meeting's recordings after its title changed. Returns the new paths.
pub fn rename_all(paths: &[PathBuf], m: &Meeting) -> Vec<PathBuf> {
    let base = base_name(m);
    paths
        .iter()
        .map(|old| {
            let Some(dir) = old.parent() else { return old.clone() };
            let stem = old.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            // Keep a " (part N)" suffix if there was one.
            let part = stem.rfind(" (part ").map(|i| stem[i..].to_string()).unwrap_or_default();
            let wanted = format!("{base}{part}");
            if stem == wanted || !old.exists() {
                return old.clone();
            }
            let new = unique(dir, &wanted, "wav");
            match std::fs::rename(old, &new) {
                Ok(()) => new,
                Err(_) => old.clone(),
            }
        })
        .collect()
}

pub fn encode_paths(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>().join("\n")
}

pub fn decode_paths(s: &str) -> Vec<PathBuf> {
    s.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from).collect()
}

/// Open a folder, or reveal a file, in Explorer / Finder / the Linux file manager.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        if path.is_file() {
            // explorer needs `/select,"path"` as one raw argument.
            std::process::Command::new("explorer")
                .raw_arg(format!("/select,\"{}\"", path.display()))
                .spawn()?;
        } else {
            std::process::Command::new("explorer").arg(path).spawn()?;
        }
    }
    #[cfg(target_os = "macos")]
    {
        if path.is_file() {
            std::process::Command::new("open").arg("-R").arg(path).spawn()?;
        } else {
            std::process::Command::new("open").arg(path).spawn()?;
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if path.is_file() { path.parent().unwrap_or(path) } else { path };
        std::process::Command::new("xdg-open").arg(target).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meeting(title: &str) -> Meeting {
        // 2026-12-01 14:05 local time.
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 12, 1)
            .unwrap()
            .and_hms_opt(14, 5, 0)
            .unwrap()
            .and_local_timezone(chrono::Local)
            .unwrap()
            .timestamp_millis();
        Meeting {
            id: "m".into(), title: title.into(), created_at: ts, started_at: Some(ts), ended_at: None,
            duration_ms: 0, notes: String::new(), summary: String::new(), summary_source: String::new(),
            status: "done".into(), has_audio: true, recording_path: String::new(),
        }
    }

    #[test]
    fn names_are_dated_and_safe() {
        assert_eq!(base_name(&meeting("Weekly sync")), "2026-12-01 14.05 — Weekly sync");
        assert_eq!(base_name(&meeting("Meeting · Dec 1, 2:05 PM")), "2026-12-01 14.05 — Meeting");
        assert_eq!(base_name(&meeting("Q3: plan/budget?  review")), "2026-12-01 14.05 — Q3 plan budget review");
        assert_eq!(base_name(&meeting("   ")), "2026-12-01 14.05");
    }

    #[test]
    fn export_mixes_and_renames() {
        let dir = std::env::temp_dir().join(format!("gz-rec-{}", uuid::Uuid::new_v4()));
        let take = dir.join("take");
        std::fs::create_dir_all(&take).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 16_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        for (name, n) in [("mic.wav", 16_000), ("system.wav", 32_000)] {
            let mut w = hound::WavWriter::create(take.join(name), spec).unwrap();
            for i in 0..n {
                w.write_sample(((i as f32 * 0.05).sin() * 8000.0) as i16).unwrap();
            }
            w.finalize().unwrap();
        }
        let root = dir.join("Recordings");
        let m = meeting("Weekly sync");
        let a = export_take(&root, &m, &take, None).unwrap().unwrap();
        assert_eq!(a.file_name().unwrap().to_string_lossy(), "2026-12-01 14.05 — Weekly sync.wav");
        assert_eq!(hound::WavReader::open(&a).unwrap().duration(), 32_000);
        let b = export_take(&root, &m, &take, Some(2)).unwrap().unwrap();
        assert_eq!(b.file_name().unwrap().to_string_lossy(), "2026-12-01 14.05 — Weekly sync (part 2).wav");

        let renamed = rename_all(&[a.clone(), b.clone()], &meeting("Roadmap review"));
        let names: Vec<String> = renamed.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, ["2026-12-01 14.05 — Roadmap review.wav", "2026-12-01 14.05 — Roadmap review (part 2).wav"]);
        assert!(!a.exists() && renamed[0].exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
