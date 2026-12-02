# Privacy Policy

**The Potential Dropout Notetaker**
Last updated: December 2, 2026 · Version 1

The Potential Dropout Notetaker is built so that **your recordings and transcripts stay on your computer.** This policy explains what the app stores, what (little) it sends over the network, and your responsibilities toward the people you record.

## 1. What we collect

**Nothing.** We do not run servers that receive your audio, transcripts, notes, settings, contacts or usage data. The app has **no analytics, telemetry, advertising or tracking**, and no account to sign up for.

## 2. What the app stores on your computer

| Data | Where | Notes |
|---|---|---|
| Meeting audio (mic and computer audio) | App data folder while processing; your Recordings folder if **Keep meeting audio** is on | Turn audio-keeping off to store text only. |
| Transcripts, notes, summaries, AI chat history | `vault.db` (SQLite) in the app data folder | Searchable locally. Deleted when you delete a meeting. |
| Settings | `settings.json` in the app data folder | |
| API keys you enter (optional) | Your operating system's keychain (Windows Credential Manager, macOS Keychain, Linux Secret Service) | |
| Speech models | `models/` in the app data folder | Downloaded once. |

App data folder: Windows `%APPDATA%\com.thepotentialdropout.notetaker`, macOS `~/Library/Application Support/com.thepotentialdropout.notetaker`, Linux `~/.local/share/com.thepotentialdropout.notetaker`. You can open it from **Settings → Privacy & storage**, and delete anything at any time. Uninstalling the app does not remove this folder automatically; delete it to erase everything.

## 3. Network connections the app makes

The app only connects to the internet in these cases:

- **Downloading speech models** from Hugging Face (`huggingface.co`), when you choose a model. Hugging Face sees your IP address and the file requested.
- **Optional AI features**, only if you turn them on and choose a cloud or subscription provider (Anthropic, OpenAI, Google). The **text** of the relevant meeting's notes and transcript (never audio) is sent to that provider under your own account, and is governed by their privacy policy. Local providers (Ollama, LM Studio, llama.cpp, Jan, vLLM) run on your computer.
- **Links you click** (for example Patreon, install guides or this policy) open in your web browser.

The app does not check for updates in the background.

## 4. Microphone, system audio and meeting detection

- The app uses your microphone and computer audio **only while you are recording**.
- **Meeting detection** (on by default, can be turned off) checks every 2 seconds which apps are using the microphone, so it can offer to record. It reads only app names, never audio, and nothing is recorded until you click **Record**.
- On macOS, system audio is captured with Apple's ScreenCaptureKit; the app requests screen-recording permission but captures **audio only**, never images of your screen.

## 5. The people you record

When you record a meeting, you collect the voices and words of other people. Under privacy laws such as the GDPR and UK GDPR, **you** (not us) are the controller of that data. You are responsible for:

- informing participants and obtaining any consent the law requires ([Recording Consent](CONSENT.md));
- having a lawful basis to process their personal data;
- keeping recordings secure, retaining them only as long as needed, and deleting them on request; and
- honoring any requests they make about their data.

## 6. Children

The Software is not directed to children under 16, and should not be used to record children without the consent of a parent or guardian where required.

## 7. Security

Your data is only as secure as your computer. Use full-disk encryption, a strong login password and up-to-date software. The app hides its own windows from screen sharing (Windows and macOS) to avoid revealing transcripts during presentations.

## 8. Changes

We will update this policy if the app's data practices change. The date and version at the top show which applies, and the app will ask you to review material changes.

## 9. Contact

Questions about privacy: thepotentialdropout@gmail.com · https://thepotentialdropout.com
