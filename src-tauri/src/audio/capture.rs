//! Native audio capture.
//!
//! | Platform | Microphone (`[Me]`) | System audio (`[Others]`)                         |
//! |----------|---------------------|---------------------------------------------------|
//! | Windows  | cpal / WASAPI       | cpal WASAPI loopback on the output device         |
//! | macOS    | cpal / CoreAudio    | ScreenCaptureKit audio (macOS 13+)                |
//! | Linux    | cpal / ALSA         | PulseAudio / PipeWire monitor source via `parec`  |
//!
//! Every source delivers mono f32 frames at its native rate over a channel; resampling to
//! 16 kHz happens on a separate processor thread so audio callbacks never block.

use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, SizedSample};
use crossbeam_channel::{bounded, Sender};
use serde::Serialize;
use std::thread::JoinHandle;

use super::resample::downmix;

/// Keeps a capture alive; dropping or calling `stop` ends it.
pub struct CaptureHandle {
    stop_tx: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
    pub sample_rate: u32,
    pub device_name: String,
}

impl CaptureHandle {
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceList {
    pub inputs: Vec<AudioDevice>,
    /// Devices that can be used as the system-audio source. Empty on macOS, where
    /// ScreenCaptureKit captures the whole system mix.
    pub system_sources: Vec<AudioDevice>,
    pub system_source_note: String,
}

fn device_name(d: &cpal::Device) -> String {
    d.description()
        .map(|desc| desc.name().to_string())
        .unwrap_or_else(|_| "Unknown device".into())
}

fn device_id(d: &cpal::Device) -> String {
    d.id().map(|id| id.to_string()).unwrap_or_default()
}

pub fn list_devices() -> DeviceList {
    let host = cpal::default_host();
    let default_in = host.default_input_device().map(|d| device_id(&d));
    let inputs = host
        .input_devices()
        .map(|it| {
            it.map(|d| {
                let id = device_id(&d);
                AudioDevice {
                    is_default: Some(&id) == default_in.as_ref(),
                    name: device_name(&d),
                    id,
                }
            })
            .collect()
        })
        .unwrap_or_default();

    #[cfg(target_os = "windows")]
    let (system_sources, note) = {
        let default_out = host.default_output_device().map(|d| device_id(&d));
        let outs = host
            .output_devices()
            .map(|it| {
                it.map(|d| {
                    let id = device_id(&d);
                    AudioDevice {
                        is_default: Some(&id) == default_out.as_ref(),
                        name: device_name(&d),
                        id,
                    }
                })
                .collect()
            })
            .unwrap_or_default();
        (outs, "Captured with WASAPI loopback from the selected output device.".to_string())
    };
    #[cfg(target_os = "macos")]
    let (system_sources, note) = (
        Vec::new(),
        "Captured with ScreenCaptureKit (needs Screen & System Audio Recording permission)."
            .to_string(),
    );
    #[cfg(all(unix, not(target_os = "macos")))]
    let (system_sources, note) = (
        linux::list_monitor_sources(),
        "Captured from the PulseAudio/PipeWire monitor source (needs `parec`, from pulseaudio-utils)."
            .to_string(),
    );

    DeviceList {
        inputs,
        system_sources,
        system_source_note: note,
    }
}

fn find_device(devices: impl Iterator<Item = cpal::Device>, wanted: &str) -> Option<cpal::Device> {
    devices.into_iter().find(|d| device_id(d) == wanted)
}

/// Start capturing the microphone. `on_data` receives mono f32 at `sample_rate`.
pub fn start_microphone(device: Option<String>, on_data: Sender<Vec<f32>>) -> Result<CaptureHandle> {
    let host = cpal::default_host();
    let dev = match device.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => host
            .input_devices()
            .ok()
            .and_then(|mut it| find_device(&mut it, id))
            .or_else(|| host.default_input_device()),
        None => host.default_input_device(),
    }
    .ok_or_else(|| anyhow!("No microphone found"))?;
    let config = dev
        .default_input_config()
        .context("microphone has no usable input configuration")?;
    run_cpal_stream(dev, config, on_data)
}

/// Start capturing system audio (everything the other participants say).
pub fn start_system_audio(device: Option<String>, on_data: Sender<Vec<f32>>) -> Result<CaptureHandle> {
    #[cfg(target_os = "windows")]
    {
        let host = cpal::default_host();
        let dev = match device.as_deref().filter(|s| !s.is_empty()) {
            Some(id) => host
                .output_devices()
                .ok()
                .and_then(|mut it| find_device(&mut it, id))
                .or_else(|| host.default_output_device()),
            None => host.default_output_device(),
        }
        .ok_or_else(|| anyhow!("No output device found for loopback capture"))?;
        // Building an *input* stream on an *output* device puts WASAPI in loopback mode.
        let config = dev
            .default_output_config()
            .context("output device has no usable configuration")?;
        run_cpal_stream(dev, config, on_data)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = device;
        macos::start(on_data)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        linux::start(device, on_data)
    }
}

fn run_cpal_stream(
    dev: cpal::Device,
    config: cpal::SupportedStreamConfig,
    on_data: Sender<Vec<f32>>,
) -> Result<CaptureHandle> {
    let sample_rate = config.sample_rate();
    let name = device_name(&dev);
    let (stop_tx, stop_rx) = bounded::<()>(1);
    let (ready_tx, ready_rx) = bounded::<Result<()>>(1);

    // cpal streams are not Send on every platform, so the stream lives on its own thread.
    let thread = std::thread::Builder::new()
        .name("audio-capture".into())
        .spawn(move || {
            let channels = config.channels() as usize;
            let format = config.sample_format();
            let stream_config: cpal::StreamConfig = config.into();
            let stream = match format {
                SampleFormat::F32 => build::<f32>(&dev, &stream_config, channels, on_data),
                SampleFormat::I16 => build::<i16>(&dev, &stream_config, channels, on_data),
                SampleFormat::I32 => build::<i32>(&dev, &stream_config, channels, on_data),
                SampleFormat::U16 => build::<u16>(&dev, &stream_config, channels, on_data),
                SampleFormat::U8 => build::<u8>(&dev, &stream_config, channels, on_data),
                SampleFormat::I8 => build::<i8>(&dev, &stream_config, channels, on_data),
                other => Err(anyhow!("unsupported sample format {other:?}")),
            };
            let stream = match stream.and_then(|s| s.play().map(|_| s).map_err(Into::into)) {
                Ok(s) => s,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let _ = ready_tx.send(Ok(()));
            let _ = stop_rx.recv();
            drop(stream);
        })?;

    ready_rx
        .recv()
        .map_err(|_| anyhow!("audio thread exited unexpectedly"))??;

    Ok(CaptureHandle {
        stop_tx: Some(stop_tx),
        thread: Some(thread),
        sample_rate,
        device_name: name,
    })
}

fn build<T>(
    dev: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    tx: Sender<Vec<f32>>,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: cpal::FromSample<T>,
{
    let stream = dev.build_input_stream::<T, _, _>(
        config.clone(),
        move |data: &[T], _| {
            let floats: Vec<f32> = data.iter().map(|s| cpal::Sample::to_sample::<f32>(*s)).collect();
            let _ = tx.try_send(downmix(&floats, channels));
        },
        |err| log::warn!("audio stream error: {err}"),
        None,
    )?;
    Ok(stream)
}

// ---------------------------------------------------------------------------------------------
// macOS: ScreenCaptureKit system audio
// ---------------------------------------------------------------------------------------------
#[cfg(target_os = "macos")]
mod macos {
    use super::CaptureHandle;
    use anyhow::{anyhow, Result};
    use crossbeam_channel::{bounded, Sender};
    use screencapturekit::prelude::*;

    const SCK_RATE: u32 = 48_000;

    struct AudioHandler {
        tx: Sender<Vec<f32>>,
    }

    impl SCStreamOutputTrait for AudioHandler {
        fn did_output_sample_buffer(&self, sample: CMSampleBuffer, output_type: SCStreamOutputType) {
            if !matches!(output_type, SCStreamOutputType::Audio) {
                return;
            }
            let Ok(list) = sample.audio_buffer_list() else { return };
            // SCK delivers non-interleaved f32: one buffer per channel. Average them to mono.
            let mut mono: Vec<f32> = Vec::new();
            let mut n_buffers = 0usize;
            for buf in list.iter() {
                let bytes = buf.data();
                let samples: Vec<f32> = bytes
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                if mono.is_empty() {
                    mono = samples;
                } else {
                    for (m, s) in mono.iter_mut().zip(samples.iter()) {
                        *m += *s;
                    }
                }
                n_buffers += 1;
            }
            if n_buffers > 1 {
                for m in mono.iter_mut() {
                    *m /= n_buffers as f32;
                }
            }
            if !mono.is_empty() {
                let _ = self.tx.try_send(mono);
            }
        }
    }

    struct VideoSink;
    impl SCStreamOutputTrait for VideoSink {
        fn did_output_sample_buffer(&self, _s: CMSampleBuffer, _t: SCStreamOutputType) {}
    }

    pub fn start(tx: Sender<Vec<f32>>) -> Result<CaptureHandle> {
        let (stop_tx, stop_rx) = bounded::<()>(1);
        let (ready_tx, ready_rx) = bounded::<Result<()>>(1);
        let thread = std::thread::Builder::new()
            .name("sck-audio".into())
            .spawn(move || {
                let run = || -> Result<SCStream> {
                    let content = SCShareableContent::get().map_err(|e| {
                        anyhow!("Screen Recording permission is required for system audio: {e:?}")
                    })?;
                    let display = content
                        .displays()
                        .into_iter()
                        .next()
                        .ok_or_else(|| anyhow!("no display found"))?;
                    let filter = SCContentFilter::create()
                        .with_display(&display)
                        .with_excluding_windows(&[])
                        .build()
                        .map_err(|e| anyhow!("{e:?}"))?;
                    // Tiny video size: we only want audio, but SCK always produces frames.
                    let config = SCStreamConfiguration::new()
                        .with_width(2)
                        .with_height(2)
                        .with_captures_audio(true)
                        .with_excludes_current_process_audio(true)
                        .with_sample_rate(SCK_RATE as i32)
                        .with_channel_count(2);
                    let mut stream = SCStream::new(&filter, &config).map_err(|e| anyhow!("{e:?}"))?;
                    stream
                        .add_output_handler(VideoSink, SCStreamOutputType::Screen)
                        .map_err(|e| anyhow!("{e:?}"))?;
                    stream
                        .add_output_handler(AudioHandler { tx }, SCStreamOutputType::Audio)
                        .map_err(|e| anyhow!("{e:?}"))?;
                    stream.start_capture().map_err(|e| anyhow!("{e:?}"))?;
                    Ok(stream)
                };
                match run() {
                    Ok(stream) => {
                        let _ = ready_tx.send(Ok(()));
                        let _ = stop_rx.recv();
                        let _ = stream.stop_capture();
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })?;
        ready_rx
            .recv()
            .map_err(|_| anyhow!("ScreenCaptureKit thread exited"))??;
        Ok(CaptureHandle {
            stop_tx: Some(stop_tx),
            thread: Some(thread),
            sample_rate: SCK_RATE,
            device_name: "System audio (ScreenCaptureKit)".into(),
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Linux: PulseAudio / PipeWire monitor source through `parec`
// ---------------------------------------------------------------------------------------------
#[cfg(all(unix, not(target_os = "macos")))]
mod linux {
    use super::{AudioDevice, CaptureHandle};
    use anyhow::{anyhow, Context, Result};
    use crossbeam_channel::{bounded, Sender};
    use std::io::Read;
    use std::process::{Command, Stdio};

    const RATE: u32 = 48_000;

    pub fn list_monitor_sources() -> Vec<AudioDevice> {
        let mut out = vec![AudioDevice {
            id: "@DEFAULT_MONITOR@".into(),
            name: "Default output (monitor)".into(),
            is_default: true,
        }];
        if let Ok(o) = Command::new("pactl").args(["list", "short", "sources"]).output() {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                let cols: Vec<&str> = line.split('\t').collect();
                if let Some(name) = cols.get(1) {
                    if name.ends_with(".monitor") {
                        out.push(AudioDevice {
                            id: name.to_string(),
                            name: name.to_string(),
                            is_default: false,
                        });
                    }
                }
            }
        }
        out
    }

    pub fn start(device: Option<String>, tx: Sender<Vec<f32>>) -> Result<CaptureHandle> {
        let source = device
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "@DEFAULT_MONITOR@".into());
        let mut child = Command::new("parec")
            .args([
                format!("--device={source}"),
                "--format=float32le".into(),
                format!("--rate={RATE}"),
                "--channels=1".into(),
                "--latency-msec=50".into(),
                "--raw".into(),
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("could not start `parec` (install pulseaudio-utils / pipewire-pulse)")?;
        let mut stdout = child.stdout.take().ok_or_else(|| anyhow!("no parec stdout"))?;
        let (stop_tx, stop_rx) = bounded::<()>(1);

        let reader = std::thread::spawn(move || {
            let mut buf = vec![0u8; 4096];
            let mut carry: Vec<u8> = Vec::new();
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        carry.extend_from_slice(&buf[..n]);
                        let whole = carry.len() / 4 * 4;
                        let samples: Vec<f32> = carry[..whole]
                            .chunks_exact(4)
                            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                            .collect();
                        carry.drain(..whole);
                        if tx.send(samples).is_err() {
                            break;
                        }
                    }
                }
            }
        });

        let thread = std::thread::spawn(move || {
            let _ = stop_rx.recv();
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
        });

        Ok(CaptureHandle {
            stop_tx: Some(stop_tx),
            thread: Some(thread),
            sample_rate: RATE,
            device_name: format!("{source}"),
        })
    }
}
