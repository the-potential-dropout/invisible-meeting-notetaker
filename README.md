# The Potential Dropout Notetaker

**by [The Potential Dropout](https://thepotentialdropout.com)** · invisible, local-first meeting notes · [♥ Support on Patreon](https://www.patreon.com/cw/ThePotentialDropout)

### [⬇ Download for Windows, macOS and Linux](https://the-potential-dropout.github.io/invisible-meeting-notetaker/)

> [!WARNING]
> **Get consent before you record.** This app does not add a bot to your call, so **other participants are not notified**.
> You must tell everyone and get their consent before recording or transcribing a meeting. In many places
> (for example California, Florida, Illinois, Pennsylvania, Washington and many countries) recording without
> **everyone's** consent is illegal. You are responsible for following the laws that apply to you.
> Read the [Recording Consent](legal/CONSENT.md) notice and the [Terms of Use](legal/TERMS.md).

A local-first, source-available meeting notetaker for **Windows, macOS and Linux**. No bot joins your call.

> **License:** free for personal, educational and other noncommercial use under the [PolyForm Noncommercial License 1.0.0](LICENSE).
> **Commercial use requires a license.** Email **[thepotentialdropout@gmail.com](mailto:thepotentialdropout@gmail.com)** or visit **[thepotentialdropout.com](https://thepotentialdropout.com)**.

It records your **microphone** and your **computer's audio** at the same time, transcribes both **on your own machine** with [whisper.cpp](https://github.com/ggml-org/whisper.cpp), and keeps every transcript in a searchable local vault. AI summaries are optional.

- 🎙️ **Two channels, no diarization needed.** Your mic is `[Me]` and system audio is `[Others]`, so the transcript always knows which side spoke.
- 🔒 **Audio never leaves your computer.** Transcription is 100% offline. Audio can be deleted right after transcription.
- 🎯 **Transcript quality first.** Live captions while you talk, then a **high-accuracy pass** over the full recording when you stop (see [below](#how-transcription-works)).
- 🔎 **Searchable vault.** Every meeting, note and transcript is stored in local SQLite with full-text search (FTS5).
- 📝 **Scratchpad notes** in Markdown, next to the live transcript.
- 🧾 **Summaries are optional.** A fully local summary is built in. AI enhancement and "Ask this meeting" are opt-in, send **text only**, and can use **local open-source models (Ollama, LM Studio…)** or **AI apps already on your computer (Claude Code, Codex, Gemini CLI)**, no API key needed.
- 🫥 **Invisible.** The app hides its own windows from screen sharing (Windows & macOS), lives in the system tray, and has a small floating recorder.
- 🔔 **Notices your meetings.** It starts at login and waits in the tray. When Zoom, Teams, Google Meet (or any browser meeting), Slack, Discord, Webex, Cal.com Video or another call app turns on your mic, a small window offers **Record**. While recording it shows a **live transcript**, and it stops on its own when the meeting ends.
- 🎧 **Recordings you can find.** Each meeting is saved as a dated audio file, e.g. `2026-12-01 14.05 — Weekly sync.wav`, in `Documents/The Potential Dropout Notetaker/Recordings`. One click opens the folder or highlights a meeting's file.


## Screenshots

![Recording a meeting: live transcript with Me / Others, level meters and your notes](docs/screenshots/meeting-live.png)

| | |
|---|---|
| ![Meeting detected prompt](docs/screenshots/mini-prompt.png)<br>**Meeting detected.** Pops up when Zoom, Teams, Meet or any call app uses your mic. | ![Floating live transcript](docs/screenshots/mini-live.png)<br>**Floating recorder** with live transcript, always on top. |
| ![AI summary](docs/screenshots/summary.png)<br>**Enhanced notes, summary, decisions and action items**, here with a local Qwen model through Ollama. | ![Search](docs/screenshots/search.png)<br>**Instant search** across every transcript and note. |
| ![Before you start: terms and recording consent](docs/screenshots/terms.png)<br>**Consent first.** Every user must agree to get participants' consent before recording. | ![Floating recorder with consent message](docs/screenshots/mini-live.png)<br>**One-click consent message** to paste into the meeting chat. |
| ![Guided AI setup](docs/screenshots/settings-ai.png)<br>**Guided AI setup** with live status and a connection test. | ![Meetings and startup settings](docs/screenshots/settings-meetings.png)<br>**Runs in the background** and detects meetings. |

<sub>Screenshots use fictional demo data. Regenerate them with `npm run screenshots`.</sub>

---

## Install

**[Open the download page](https://the-potential-dropout.github.io/invisible-meeting-notetaker/)**. It picks the right installer for your computer. You can also get the files from the [Releases page](../../releases) (files are named `The Potential Dropout Notetaker_…`):

| System | File |
|---|---|
| Windows 10/11 | `*_x64-setup.exe` (or `.msi`) |
| macOS 13+ (Apple Silicon) | `*_aarch64.dmg` |
| macOS 13+ (Intel) | `*_x64.dmg` |
| Linux | `.AppImage`, `.deb` or `.rpm` |

On first launch the app asks you to download one speech model (once). After that it works offline.

### Pin it to your taskbar / dock

- **Windows:** open the app, then right-click its icon in the taskbar → **Pin to taskbar**. (You can also find it in the Start menu → right-click → **Pin to taskbar**.)
- **macOS:** open the app, then right-click its icon in the Dock → **Options → Keep in Dock**.
- **Linux (GNOME/KDE):** open the app, right-click its icon in the dock/panel → **Add to Favorites / Pin to Task Manager**.

Closing the main window keeps the app running in the system tray (menu bar on macOS), so recording never stops by accident. Use **Quit** from the tray menu to exit.

### Permissions

| System | What to allow |
|---|---|
| Windows | Microphone access (Settings → Privacy & security → Microphone → *Let desktop apps access your microphone*). System audio uses WASAPI loopback: no drivers or virtual cables. |
| macOS | **Microphone**, and **Screen & System Audio Recording** (System Settings → Privacy & Security). Only audio is captured, never video. Restart the app after granting. |
| Linux | Needs PulseAudio or PipeWire (with `pipewire-pulse`) and `parec` (package `pulseaudio-utils`). System audio comes from your output's *monitor* source. |

---

## Meeting detection

The notetaker waits quietly in the system tray (it starts at login; turn this off in **Settings → Meetings & startup**). Every 2 seconds it checks which apps are using the microphone:

| System | How it knows |
|---|---|
| Windows | The live list of apps recording from each microphone (WASAPI audio sessions), plus Windows' microphone privacy record |
| macOS | Whether the microphone is in use (CoreAudio), plus which meeting app is open |
| Linux | PulseAudio / PipeWire recording streams (`pactl`) |

When a call app or a browser starts using the mic, a small window offers **Record & transcribe** or **Not now**. Nothing is recorded until you click. While recording, the same window shows the timer, level meters and a live transcript (it can be collapsed). If the recording was started from a detected meeting, it stops automatically about 45 seconds after the meeting app releases the microphone.

Recognized apps include Zoom, Microsoft Teams, Google Meet / Cal.com Video / any web meeting (via Chrome, Edge, Firefox, Brave, Arc, Safari, Opera, Vivaldi), Slack, Discord, Webex, Skype, FaceTime, GoTo, RingCentral, Amazon Chime, WhatsApp, Telegram, Signal, Tencent Meeting, Lark/Feishu and DingTalk.

## How transcription works

```
 Microphone ──► 16 kHz mono ─┐                       ┌─► live captions (greedy decoding, 2–10 s chunks)
                             ├─► voice activity ─────┤
 System audio ─► 16 kHz mono ┘   detection           └─► full recording ─► high-accuracy pass when you stop
                                                                            (≤28 s windows + beam search)
```

1. **Capture.** Each channel is captured natively (WASAPI loopback on Windows, ScreenCaptureKit on macOS, the PulseAudio/PipeWire monitor on Linux), downmixed and resampled to 16 kHz mono with an FFT resampler (`rubato`).
2. **Live captions.** An adaptive, energy-based voice detector cuts each channel into 2–10 second chunks at natural pauses, and throws silence away (silence is what makes whisper invent text). Each chunk is decoded with temperature fallback, using your **custom vocabulary** and that speaker's recent text as context.
3. **High-accuracy pass.** When you stop, the full recording of each channel is cut at pauses into longer windows (up to ~28 s) and re-transcribed with **beam search (5 beams)**, each window conditioned on the text before it. Timestamps stay anchored to the real audio. This replaces the live captions and fixes most of their mistakes.
4. **Clean-up.** Known whisper artefacts ("Thanks for watching!", `[BLANK_AUDIO]`, runaway repeats) are filtered out. If you use speakers instead of headphones, lines your mic picked up from the other side are removed from `[Me]`.

You can also correct any line by double-clicking it.

**Tips for the best transcripts**
- Pick a bigger model if your machine can handle it. `large-v3-turbo` (or its quantized `q5_0` version) is the most accurate. `small.en` is the best choice for CPU-only laptops.
- Add names, products and acronyms under **Settings → Transcription → Custom vocabulary**.
- Set the meeting language explicitly instead of auto-detect.
- Turn on **Keep audio** if you'd like to re-transcribe old meetings later with a better model.

### Models

| Model | Size | Notes |
|---|---|---|
| `base.en` | 142 MB | Fastest, least accurate |
| `small.en` | 466 MB | **Recommended** for English on most machines |
| `medium.en` | 1.5 GB | More accurate; needs a GPU or a fast CPU |
| `large-v3-turbo` | 1.6 GB | Most accurate, 99 languages |
| `large-v3-turbo-q5_0` | 574 MB | Near-large accuracy at a third of the size |
| `small` | 466 MB | Multilingual |

Models are downloaded from Hugging Face (`ggerganov/whisper.cpp`) into the app's data folder.

---

## Optional: summaries and AI

Under each meeting, the **Summary** tab offers:

- **Local summary:** an extractive summary, decisions and action items, computed on your machine. Nothing is sent anywhere.
- **Enhance with AI** (opt-in): merges your rough notes with details from the transcript and returns *Enhanced Notes*, an *Executive Summary*, *Key Decisions* and *Action Items*.
- **Ask** (opt-in): chat with one meeting's transcript.

Only **text** (your notes and the transcript) is ever given to an AI model, never audio. Turn it on in **Settings → AI**. The app scans your computer and lists what it finds:

| Provider | What it is | Where the text goes | Setup |
|---|---|---|---|
| **Ollama** | Open-source models (Qwen, Gemma, Llama, Mistral, DeepSeek…) | **Stays on your computer** | Install [Ollama](https://ollama.com), run `ollama pull qwen3` (or `gemma3`, …) |
| **LM Studio / local server** | Any OpenAI-compatible local server: LM Studio, llama.cpp `llama-server`, Jan, vLLM, LocalAI | **Stays on your computer** | Start the server; the app finds the usual ports automatically |
| **Claude Code** | The `claude` app already on your computer | Anthropic, using your Claude Code sign-in and plan | Run `claude` once in a terminal to sign in |
| **Codex** | The `codex` app already on your computer | OpenAI, using your Codex / ChatGPT sign-in and plan | `codex login` |
| **Gemini CLI** | The `gemini` app already on your computer | Google, using your Gemini sign-in | Run `gemini` once to sign in |
| **Claude API** | Anthropic API, pay-as-you-go | Anthropic | Paste an API key (stored in your OS keychain) |

How the app connects:

- **Installed AI apps** (Claude Code, Codex, Gemini CLI) are run as plain text generators. Their tools are turned off (Codex runs in a read-only sandbox), they start in an empty temporary folder, the prompt is passed on stdin, and no session is saved. No API key is needed: they use their own sign-in.
- **Local models** are reached over `localhost` HTTP. For Ollama the app asks for a large context window (32K tokens by default, enough for about an hour of meeting), so long transcripts aren't cut off.
- Reasoning blocks (`<think>…</think>`) from models such as Qwen3 and DeepSeek-R1 are removed from the output.
- Use **Test connection** in Settings to check a provider. If a CLI reports you're signed out, or that a model isn't on your plan, the app shows that message.

## Build from source

### Prerequisites (all platforms)

- [Rust](https://rustup.rs) (stable)
- [Node.js](https://nodejs.org) 20+
- [CMake](https://cmake.org/download/) 3.20+
- **LLVM / libclang** (used to generate the whisper.cpp bindings)

### Windows
- Visual Studio 2022 Build Tools with **Desktop development with C++**
- LLVM: `winget install LLVM.LLVM` (or set `LIBCLANG_PATH` to a folder that contains `libclang.dll`)
- WebView2 is preinstalled on Windows 10/11.
- If you hit *path too long* errors from MSBuild, clone into a short path (e.g. `C:\src\imn`) or set `CARGO_TARGET_DIR=C:\t`.

### macOS
- Xcode Command Line Tools: `xcode-select --install`
- CMake: `brew install cmake`
- Metal GPU acceleration is enabled automatically.

### Linux (Debian/Ubuntu)
```bash
sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf \
  libasound2-dev libclang-dev cmake build-essential pulseaudio-utils
```

### Run and build
```bash
npm install
npm run tauri dev       # run in development
npm run tauri build     # build installers into src-tauri/target/release/bundle/
```

### GPU acceleration

| Platform | Backend | How |
|---|---|---|
| macOS (Apple Silicon) | Metal | On by default |
| Windows / Linux | Vulkan | Install the [Vulkan SDK](https://vulkan.lunarg.com/), then `npm run tauri build -- --features vulkan` |
| Windows / Linux | CUDA | Install the CUDA toolkit, then `npm run tauri build -- --features cuda` |

The sidebar shows the active backend (e.g. "Metal GPU active" or "CPU mode").

### Tests
```bash
cargo test --lib --manifest-path src-tauri/Cargo.toml
```

---

## Project layout

```
src-tauri/src/
  audio/capture.rs    mic + system audio capture (WASAPI loopback / ScreenCaptureKit / PulseAudio monitor)
  audio/resample.rs   streaming FFT resampler → 16 kHz mono
  audio/vad.rs        adaptive voice activity detection + chunking
  recorder.rs         capture → resample → WAV + VAD → whisper, level meters
  transcriber.rs      whisper.cpp live pass, high-accuracy final pass, hallucination + echo filters
  models.rs           model catalog + Hugging Face downloader
  db.rs               SQLite vault + FTS5 search
  summary.rs          local summary, Markdown export, optional Claude calls (text only)
  commands.rs         Tauri commands
  tray.rs             system tray menu
src/                  React + TypeScript + Tailwind UI
```

## Data location

| System | Folder |
|---|---|
| Windows | `%APPDATA%\com.thepotentialdropout.notetaker` |
| macOS | `~/Library/Application Support/com.thepotentialdropout.notetaker` |
| Linux | `~/.local/share/com.thepotentialdropout.notetaker` |

It contains `vault.db` (meetings, transcripts, notes), `settings.json`, `models/`, and `audio/` (only if you keep audio).

## Legal

- **[Recording Consent](legal/CONSENT.md):** you must tell participants and get their consent before recording.
- **[Terms of Use and Disclaimer](legal/TERMS.md):** acceptable use, no warranty, limitation of liability, accuracy of transcripts and AI output.
- **[Privacy Policy](legal/PRIVACY.md):** no data collection; everything stays on your computer unless you choose an AI provider.
- **[Third-Party Notices](legal/THIRD_PARTY_NOTICES.md):** open-source components and their licenses (whisper.cpp, OpenAI Whisper models, Tauri, React…).
- **[License](LICENSE):** PolyForm Noncommercial 1.0.0. Commercial licenses: [thepotentialdropout@gmail.com](mailto:thepotentialdropout@gmail.com).

The app asks every user to accept the Terms and the consent requirement before first use, reminds them while recording, and includes all of these documents under **Settings → Legal & consent**.

Product names such as Zoom, Microsoft Teams, Google Meet, Slack and Discord are trademarks of their owners; this project is not affiliated with them. Nothing here is legal advice.

## Support The Potential Dropout ♥

The Potential Dropout Notetaker is free and independently made. If it helps you, please support it on **[Patreon](https://www.patreon.com/cw/ThePotentialDropout)**. It keeps the app free and funds new features. There's also a **Support** button in the app's sidebar.

## Contributing

Issues and pull requests are welcome. Please run `cargo test` and `npm run build` before opening a PR. By contributing, you agree that The Potential Dropout may distribute your contribution under this project's license and under commercial licenses.

## License

Copyright © 2026 [The Potential Dropout](https://thepotentialdropout.com).

The source code is public. It is licensed under the [PolyForm Noncommercial License 1.0.0](LICENSE).

- ✅ **Free:** personal use, study, research, education, hobby projects, nonprofits and government institutions.
- 💼 **Commercial use** (inside a company, in a paid product or service, or for any commercial advantage) **needs a commercial license.** Email **[thepotentialdropout@gmail.com](mailto:thepotentialdropout@gmail.com)** or visit **[thepotentialdropout.com](https://thepotentialdropout.com)**.

The first versions of this repository (before the rename) were released under the MIT License; copies obtained then remain under MIT.
