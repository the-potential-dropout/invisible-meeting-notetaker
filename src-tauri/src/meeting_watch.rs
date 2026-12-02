//! Meeting detection: notices when a meeting app (or a browser tab) starts using the
//! microphone, and offers to record.
//!
//! | Platform | Signal                                                                  |
//! |----------|-------------------------------------------------------------------------|
//! | Windows  | Windows' own "which app is using the mic" record (CapabilityAccessManager) |
//! | Linux    | PulseAudio / PipeWire recording streams (`pactl list source-outputs`)   |
//! | macOS    | CoreAudio "input device is running somewhere" + which meeting app is open |
//!
//! Polls every 2 seconds; reading these is cheap. Nothing is recorded until you click Record.

use crate::AppState;
use serde::Serialize;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Hash)]
pub struct MicUser {
    /// Stable key for this app (exe path / package / binary name).
    pub key: String,
    /// Friendly name: "Zoom", "Microsoft Teams", "Browser meeting"…
    pub app: String,
}

#[derive(Default)]
pub struct WatchState {
    /// The meeting we're currently offering to record.
    pub prompt: Option<MicUser>,
    /// Apps the user said "Not now" to; cleared when they stop using the mic.
    pub dismissed: HashSet<String>,
    /// Recording started from a detected meeting: auto-stop when this app releases the mic.
    pub auto_key: Option<String>,
    gone_since: Option<Instant>,
}

/// Map a process / package name to a meeting app. `None` = not a meeting app.
pub fn classify(raw: &str) -> Option<&'static str> {
    let s = raw.to_lowercase();
    let name = s.rsplit(['#', '\\', '/']).next().unwrap_or(&s);
    // Program name without extension, for exact matches of short names.
    let stem = name.trim_end_matches(".exe").trim_end_matches(".app");
    const OWN: &[&str] = &["potential-dropout", "genzineers", "claude", "parec", "pacat", "pw-record"];
    if OWN.iter().any(|o| name.contains(o)) {
        return None;
    }
    const APPS: &[(&str, &str)] = &[
        ("ms-teams", "Microsoft Teams"),
        ("msteams", "Microsoft Teams"),
        ("teams", "Microsoft Teams"),
        ("zoom", "Zoom"),
        ("slack", "Slack"),
        ("discord", "Discord"),
        ("webex", "Webex"),
        ("ciscocollab", "Webex"),
        ("atmgr", "Webex"),
        ("skype", "Skype"),
        ("facetime", "FaceTime"),
        ("g2m", "GoTo Meeting"),
        ("gotomeeting", "GoTo Meeting"),

        ("ringcentral", "RingCentral"),
        ("bluejeans", "BlueJeans"),
        ("chime", "Amazon Chime"),
        ("whatsapp", "WhatsApp"),
        ("telegram", "Telegram"),

        ("wemeet", "Tencent Meeting"),
        ("voovmeeting", "VooV Meeting"),
        ("wechat", "WeChat"),
        ("weixin", "WeChat"),

        ("feishu", "Feishu"),
        ("dingtalk", "DingTalk"),

        ("whereby", "Whereby"),
        ("jitsi", "Jitsi"),

        ("mattermost", "Mattermost"),
        ("rocket.chat", "Rocket.Chat"),
        ("zulip", "Zulip"),
        ("facebook", "Messenger"),
        ("messenger", "Messenger"),
    ];
    if let Some((_, n)) = APPS.iter().find(|(k, _)| name.contains(k)) {
        return Some(n);
    }
    // Short names: exact program-name match only.
    const EXACT: &[(&str, &str)] = &[
        ("goto", "GoTo"),
        ("signal", "Signal"),
        ("lark", "Lark"),
        ("gather", "Gather"),
        ("around", "Around"),
        ("tuple", "Tuple"),
        ("element", "Element"),
    ];
    if let Some((_, n)) = EXACT.iter().find(|(k, _)| stem == *k) {
        return Some(n);
    }
    // Web meetings: Google Meet, Cal.com Video, Zoom/Teams web, Whereby, Daily…
    const BROWSERS: &[&str] = &[
        "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "safari", "chromium", "thorium", "zen",
        "google chrome", "microsoft edge", "orion", "sidekick", "comet", "dia",
    ];
    if BROWSERS.iter().any(|b| stem == *b) || stem.ends_with("browser") {
        return Some("Browser meeting");
    }
    None
}

/// Apps currently using the microphone (all of them, before classification).
pub fn mic_users() -> Vec<(String, String)> {
    platform::mic_users()
}

#[cfg(target_os = "windows")]
mod platform {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

    fn active(k: &RegKey) -> bool {
        let start: u64 = k.get_value("LastUsedTimeStart").unwrap_or(0);
        let stop: u64 = k.get_value("LastUsedTimeStop").unwrap_or(1);
        start > 0 && stop == 0
    }

    /// Live: processes with an active recording session on any microphone (WASAPI).
    fn active_capture_sessions() -> Vec<(String, String)> {
        use windows::core::{Interface, PWSTR};
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::Media::Audio::{
            eCapture, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
            MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
        };
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        let mut out = Vec::new();
        let own = std::process::id();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(en): windows::core::Result<IMMDeviceEnumerator> = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
                return out;
            };
            let Ok(devices) = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) else { return out };
            let n = devices.GetCount().unwrap_or(0);
            for i in 0..n {
                let Ok(dev) = devices.Item(i) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(sessions) = mgr.GetSessionEnumerator() else { continue };
                for j in 0..sessions.GetCount().unwrap_or(0) {
                    let Ok(ctl) = sessions.GetSession(j) else { continue };
                    if ctl.GetState().ok() != Some(AudioSessionStateActive) {
                        continue;
                    }
                    let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                    let Ok(pid) = ctl2.GetProcessId() else { continue };
                    if pid == 0 || pid == own {
                        continue;
                    }
                    let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
                    let _ = CloseHandle(h);
                    if ok {
                        let path = String::from_utf16_lossy(&buf[..len as usize]);
                        let exe = path.rsplit('\\').next().unwrap_or(&path).to_string();
                        out.push((path.replace('\\', "#"), exe));
                    }
                }
            }
        }
        out
    }

    /// (key, display name)
    pub fn mic_users() -> Vec<(String, String)> {
        let mut out = active_capture_sessions();
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(base) = hk.open_subkey(BASE) else { return out };
        // Store / packaged apps (e.g. new Teams, Skype).
        for name in base.enum_keys().filter_map(|k| k.ok()) {
            if name == "NonPackaged" {
                continue;
            }
            if let Ok(k) = base.open_subkey(&name) {
                if active(&k) {
                    out.push((name.clone(), name));
                }
            }
        }
        // Classic desktop apps, keyed by exe path with '#' for '\'.
        if let Ok(np) = base.open_subkey("NonPackaged") {
            for name in np.enum_keys().filter_map(|k| k.ok()) {
                if let Ok(k) = np.open_subkey(&name) {
                    if active(&k) && !out.iter().any(|(key, _)| key.eq_ignore_ascii_case(&name)) {
                        let exe = name.rsplit('#').next().unwrap_or(&name).to_string();
                        out.push((name.clone(), exe));
                    }
                }
            }
        }
        out
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    /// (key, display name) from PulseAudio/PipeWire recording streams.
    pub fn mic_users() -> Vec<(String, String)> {
        let Ok(out) = std::process::Command::new("pactl").args(["list", "source-outputs"]).output() else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut users = Vec::new();
        let mut binary: Option<String> = None;
        let mut name: Option<String> = None;
        let mut flush = |b: &mut Option<String>, n: &mut Option<String>, users: &mut Vec<(String, String)>| {
            if let Some(key) = b.take().or_else(|| n.clone()) {
                let display = n.take().unwrap_or_else(|| key.clone());
                users.push((key, display));
            }
            *n = None;
        };
        for line in text.lines() {
            let l = line.trim();
            if l.starts_with("Source Output #") {
                flush(&mut binary, &mut name, &mut users);
            } else if let Some(v) = l.strip_prefix("application.process.binary = ") {
                binary = Some(v.trim_matches('"').to_string());
            } else if let Some(v) = l.strip_prefix("application.name = ") {
                name = Some(v.trim_matches('"').to_string());
            }
        }
        flush(&mut binary, &mut name, &mut users);
        users
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use coreaudio_sys::{
        AudioObjectGetPropertyData, AudioObjectID, AudioObjectPropertyAddress, UInt32,
    };

    const fn fourcc(s: &[u8; 4]) -> u32 {
        ((s[0] as u32) << 24) | ((s[1] as u32) << 16) | ((s[2] as u32) << 8) | (s[3] as u32)
    }

    fn get_u32(obj: AudioObjectID, selector: u32) -> Option<u32> {
        let addr = AudioObjectPropertyAddress {
            mSelector: selector,
            mScope: fourcc(b"glob"),
            mElement: 0,
        };
        let mut value: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as UInt32;
        let status = unsafe {
            AudioObjectGetPropertyData(
                obj,
                &addr,
                0,
                std::ptr::null(),
                &mut size,
                &mut value as *mut u32 as *mut std::ffi::c_void,
            )
        };
        (status == 0).then_some(value)
    }

    fn mic_running() -> bool {
        const SYSTEM_OBJECT: AudioObjectID = 1;
        let Some(dev) = get_u32(SYSTEM_OBJECT, fourcc(b"dIn ")) else { return false };
        get_u32(dev, fourcc(b"gone")).map(|v| v != 0).unwrap_or(false)
    }

    /// macOS has no public "which app uses the mic" API: when the mic is running, report the
    /// meeting apps that are open (or a browser).
    pub fn mic_users() -> Vec<(String, String)> {
        if !mic_running() {
            return Vec::new();
        }
        let Ok(out) = std::process::Command::new("ps").args(["-axco", "comm"]).output() else {
            return Vec::new();
        };
        let procs: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().map(|l| l.trim().to_string()).collect();
        let mut users: Vec<(String, String)> = procs
            .iter()
            .filter(|p| super::classify(p).map(|n| n != "Browser meeting").unwrap_or(false))
            .map(|p| (p.clone(), p.clone()))
            .collect();
        if users.is_empty() {
            if let Some(b) = procs.iter().find(|p| super::classify(p) == Some("Browser meeting")) {
                users.push((b.clone(), b.clone()));
            }
        }
        users.dedup();
        users
    }
}

/// Meeting apps currently using the mic.
pub fn meeting_mic_users() -> Vec<MicUser> {
    let mut seen = HashSet::new();
    mic_users()
        .into_iter()
        .filter_map(|(key, display)| classify(&display).or_else(|| classify(&key)).map(|app| MicUser { key, app: app.into() }))
        .filter(|u| seen.insert(u.key.clone()))
        .collect()
}

#[derive(Clone, Serialize)]
pub struct DetectedEvent {
    pub prompt: Option<MicUser>,
}

pub fn spawn(app: AppHandle) {
    std::thread::Builder::new()
        .name("meeting-watch".into())
        .spawn(move || {
            // Require the mic to stay in use briefly so a quick voice search doesn't trigger it.
            let mut first_seen: std::collections::HashMap<String, Instant> = Default::default();
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let st = app.state::<AppState>();
                let (enabled, auto_stop) = {
                    let s = st.settings.read();
                    // No prompts until the Terms and consent notice have been accepted.
                    (s.meeting_detection && s.terms_accepted(), s.auto_stop_when_meeting_ends)
                };
                let users = if enabled { meeting_mic_users() } else { Vec::new() };
                let keys: HashSet<String> = users.iter().map(|u| u.key.clone()).collect();
                first_seen.retain(|k, _| keys.contains(k));
                for k in &keys {
                    first_seen.entry(k.clone()).or_insert_with(Instant::now);
                }
                let recording = st.recorder.lock().is_some();

                let mut w = st.watch.lock();
                w.dismissed.retain(|k| keys.contains(k));

                if recording {
                    // Auto-stop a detected meeting once its app has released the mic for a while.
                    if let Some(k) = w.auto_key.clone() {
                        if keys.contains(&k) {
                            w.gone_since = None;
                        } else {
                            let since = *w.gone_since.get_or_insert_with(Instant::now);
                            if auto_stop && since.elapsed() > Duration::from_secs(45) {
                                w.auto_key = None;
                                w.gone_since = None;
                                drop(w);
                                let _ = crate::commands::stop(&app);
                                let _ = app.emit("meeting-auto-stopped", ());
                                continue;
                            }
                        }
                    }
                    if w.prompt.take().is_some() {
                        let _ = app.emit("meeting-detected", DetectedEvent { prompt: None });
                    }
                    continue;
                }
                w.auto_key = None;
                w.gone_since = None;

                let candidate = users
                    .into_iter()
                    .filter(|u| !w.dismissed.contains(&u.key))
                    .find(|u| first_seen.get(&u.key).map(|t| t.elapsed() >= Duration::from_secs(3)).unwrap_or(false));
                if candidate != w.prompt {
                    w.prompt = candidate.clone();
                    drop(w);
                    let _ = app.emit("meeting-detected", DetectedEvent { prompt: candidate.clone() });
                    if candidate.is_some() {
                        crate::commands::show_overlay(&app);
                    } else {
                        crate::commands::hide_overlay_if_idle(&app);
                    }
                }
            }
        })
        .expect("failed to start meeting watcher");
}

#[cfg(test)]
mod tests {
    use super::classify;

    #[test]
    fn recognizes_meeting_apps() {
        assert_eq!(classify(r"C:#Users#me#AppData#Roaming#Zoom#bin#Zoom.exe"), Some("Zoom"));
        assert_eq!(classify("MSTeams_8wekyb3d8bbwe"), Some("Microsoft Teams"));
        assert_eq!(classify(r"C:#Program Files#Google#Chrome#Application#chrome.exe"), Some("Browser meeting"));
        assert_eq!(classify("Discord.exe"), Some("Discord"));
        assert_eq!(classify("slack"), Some("Slack"));
        assert_eq!(classify("zoom.us"), Some("Zoom"));
        assert_eq!(classify(r"C:#Program Files#Audacity#Audacity.exe"), None);
        assert_eq!(classify(r"C:#Users#me#AppData#Local#The Potential Dropout Notetaker#the-potential-dropout-notetaker.exe"), None);
        assert_eq!(classify("obs64.exe"), None);
        assert_eq!(classify(r"C:#Windows#SystemApps#SearchApp.exe"), None);
        assert_eq!(classify(r"C:#Users#me#AppData#Local#Arc#Arc.exe"), Some("Browser meeting"));
        assert_eq!(classify("Google Chrome"), Some("Browser meeting"));
    }
}

#[cfg(all(test, target_os = "windows"))]
mod live {
    /// Opens the mic in this process, then checks Windows lists us as an active mic user.
    #[test]
    #[ignore]
    fn windows_reports_active_mic_user() {
        let (tx, rx) = crossbeam_channel::bounded::<Vec<f32>>(4096);
        let h = crate::audio::capture::start_microphone(None, tx).expect("mic");
        println!("capturing from: {} @ {} Hz", h.device_name, h.sample_rate);
        std::thread::sleep(std::time::Duration::from_millis(3000));
        let got: usize = rx.try_iter().map(|b| b.len()).sum();
        println!("samples received: {got}");
        // Our own process is excluded by design, so spawn a second copy of this test binary
        // that only holds the mic, and check we see *it*.
        h.stop();
        let me = std::env::current_exe().unwrap();
        let mut child = std::process::Command::new(&me)
            .args(["meeting_watch::live::hold_mic_child", "--ignored", "--exact", "--nocapture"])
            .env("GZ_HOLD_MIC", "1")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3000));
        let users = super::mic_users();
        println!("active mic users: {users:?}");
        let _ = child.kill();
        let exe = me.file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(users.iter().any(|(_, d)| d.to_lowercase() == exe), "{exe} not in {users:?}");
        std::thread::sleep(std::time::Duration::from_millis(1000));
        let after = super::mic_users();
        println!("after the other app stops: {after:?}");
        assert!(!after.iter().any(|(_, d)| d.to_lowercase() == exe));
    }

    #[test]
    #[ignore]
    fn hold_mic_child() {
        if std::env::var("GZ_HOLD_MIC").is_err() {
            return;
        }
        let (tx, _rx) = crossbeam_channel::bounded::<Vec<f32>>(4096);
        let _h = crate::audio::capture::start_microphone(None, tx).expect("mic");
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
}
