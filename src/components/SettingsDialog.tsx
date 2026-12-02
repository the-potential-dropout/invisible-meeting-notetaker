import { useEffect, useState } from "react";
import { X, FolderOpen, ShieldCheck } from "lucide-react";
import { api, errText, type DeviceList, type Settings, type Status } from "../lib/api";
import ModelList from "./ModelList";
import AiSettings from "./AiSettings";
import { LegalViewer, type LegalDoc } from "./Legal";

type Section = "meetings" | "transcription" | "audio" | "privacy" | "ai" | "legal";

const LANGUAGES: [string, string][] = [
  ["auto", "Auto-detect"], ["en", "English"], ["es", "Spanish"], ["fr", "French"], ["de", "German"],
  ["it", "Italian"], ["pt", "Portuguese"], ["nl", "Dutch"], ["pl", "Polish"], ["ru", "Russian"],
  ["uk", "Ukrainian"], ["tr", "Turkish"], ["ar", "Arabic"], ["hi", "Hindi"], ["zh", "Chinese"],
  ["ja", "Japanese"], ["ko", "Korean"], ["vi", "Vietnamese"], ["id", "Indonesian"], ["sv", "Swedish"],
];

function Toggle({ checked, onChange, label, hint }: { checked: boolean; onChange: (v: boolean) => void; label: string; hint?: string }) {
  return (
    <label className="flex items-start gap-3 py-2.5 cursor-pointer">
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`mt-0.5 w-9 h-5 rounded-full relative shrink-0 transition-colors ${checked ? "bg-emerald-600" : "bg-stone-300"}`}
      >
        <span className={`absolute top-0.5 w-4 h-4 rounded-full bg-white shadow transition-all ${checked ? "left-[18px]" : "left-0.5"}`} />
      </button>
      <span>
        <span className="block text-[13.5px] font-medium">{label}</span>
        {hint && <span className="block text-xs text-stone-500 mt-0.5 leading-relaxed">{hint}</span>}
      </span>
    </label>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="py-2.5">
      <div className="text-[13.5px] font-medium mb-1.5">{label}</div>
      {children}
      {hint && <div className="text-xs text-stone-500 mt-1.5 leading-relaxed">{hint}</div>}
    </div>
  );
}

const inputCls = "w-full text-[13px] bg-white border border-stone-300 rounded-md px-2.5 py-1.5 outline-none focus:border-stone-500";

export default function SettingsDialog({ onClose }: { onClose: () => void }) {
  const [s, setS] = useState<Settings | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [devices, setDevices] = useState<DeviceList | null>(null);
  const [section, setSection] = useState<Section>("meetings");
  const [error, setError] = useState<string | null>(null);
  const [viewer, setViewer] = useState<LegalDoc | null>(null);

  useEffect(() => {
    api.getSettings().then(setS);
    api.status().then(setStatus);
    api.listDevices().then(setDevices).catch(() => setDevices({ inputs: [], system_sources: [], system_source_note: "" }));
  }, []);

  if (!s || !status) return null;

  const update = (patch: Partial<Settings>) => {
    const next = { ...s, ...patch };
    setS(next);
    api.saveSettings(next).catch((e) => setError(errText(e)));
  };

  const nav = (id: Section, label: string) => (
    <button
      onClick={() => setSection(id)}
      className={`w-full text-left text-[13px] px-3 py-1.5 rounded-md ${section === id ? "bg-stone-200 font-medium" : "hover:bg-stone-100 text-stone-600"}`}
    >
      {label}
    </button>
  );

  const englishOnly = s.model_id.endsWith(".en");

  return (
    <div className="fixed inset-0 bg-black/30 backdrop-blur-[2px] grid place-items-center z-40 p-6" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="bg-stone-50 rounded-xl shadow-2xl w-full max-w-3xl h-[80vh] flex overflow-hidden border border-stone-200">
        <div className="w-48 border-r border-stone-200 p-3 space-y-0.5">
          <div className="text-[11px] uppercase tracking-wide text-stone-400 px-3 pb-2">Settings</div>
          {nav("meetings", "Meetings & startup")}
          {nav("transcription", "Transcription")}
          {nav("audio", "Audio sources")}
          {nav("privacy", "Privacy & storage")}
          {nav("ai", "AI (optional)")}
          {nav("legal", "Legal & consent")}
        </div>
        <div className="flex-1 flex flex-col min-w-0">
          <div className="flex items-center px-6 py-3 border-b border-stone-200">
            <h2 className="font-semibold text-[15px] capitalize">{section === "ai" ? "AI (optional)" : section === "audio" ? "Audio sources" : section === "privacy" ? "Privacy & storage" : section === "meetings" ? "Meetings & startup" : section === "legal" ? "Legal & consent" : "Transcription"}</h2>
            <span className="flex-1" />
            <button onClick={onClose} className="p-1.5 rounded-md hover:bg-stone-200 text-stone-500">
              <X size={16} />
            </button>
          </div>
          <div className="flex-1 overflow-y-auto scroll-thin px-6 py-3 divide-y divide-stone-200/70">
            {section === "meetings" && (
              <>
                <div className="py-3 text-xs text-stone-600 leading-relaxed">
                  The Potential Dropout Notetaker runs quietly in the system tray. When an app starts using your microphone for a call (Zoom, Microsoft
                  Teams, Google Meet or any browser meeting, Slack, Discord, Webex, Cal.com Video, WhatsApp…), a small window offers
                  to record. Nothing is recorded until you click <b>Record</b>.
                </div>
                <Toggle
                  checked={s.meeting_detection}
                  onChange={(v) => update({ meeting_detection: v })}
                  label="Detect meetings and offer to record"
                  hint="Checks which apps are using the microphone every 2 seconds. Very light on battery and CPU."
                />
                <Toggle
                  checked={s.launch_at_login}
                  onChange={(v) => update({ launch_at_login: v })}
                  label="Start the notetaker when I log in"
                  hint="Starts hidden in the system tray so it's always ready for your next meeting."
                />
                <Toggle
                  checked={s.auto_stop_when_meeting_ends}
                  onChange={(v) => update({ auto_stop_when_meeting_ends: v })}
                  label="Stop recording when the meeting ends"
                  hint="For recordings started from a detected meeting: stops about 45 seconds after the meeting app stops using the microphone."
                />
                <Toggle
                  checked={s.show_mini_recorder}
                  onChange={(v) => update({ show_mini_recorder: v })}
                  label="Show the floating recorder while recording"
                  hint="A small always-on-top window with the timer, level meters and controls."
                />
                <Toggle
                  checked={s.mini_show_transcript}
                  onChange={(v) => update({ mini_show_transcript: v })}
                  label="Show the live transcript in the floating recorder"
                  hint="Captions appear a few seconds after someone speaks. The full transcript is refined after the meeting."
                />
              </>
            )}

            {section === "transcription" && (
              <>
                <Field label="Speech model" hint={`Runs locally with whisper.cpp · ${status.hardware.gpu ? status.hardware.backend : `CPU, ${status.hardware.threads} threads`}`}>
                  <ModelList selected={s.model_id} onSelect={(id) => update({ model_id: id })} onError={setError} />
                </Field>
                <Field label="Language" hint={englishOnly ? "English-only models always transcribe English. Pick a multilingual model for other languages." : "Set the meeting language explicitly for best accuracy; auto-detect works per chunk."}>
                  <select disabled={englishOnly} value={englishOnly ? "en" : s.language} onChange={(e) => update({ language: e.target.value })} className={inputCls}>
                    {LANGUAGES.map(([code, name]) => (
                      <option key={code} value={code}>
                        {name}
                      </option>
                    ))}
                  </select>
                </Field>
                <Field
                  label="Custom vocabulary"
                  hint="Names, products, acronyms and jargon, comma-separated. Whisper is biased toward these spellings."
                >
                  <textarea
                    value={s.vocabulary}
                    onChange={(e) => setS({ ...s, vocabulary: e.target.value })}
                    onBlur={() => update({ vocabulary: s.vocabulary })}
                    rows={3}
                    placeholder="e.g. Priya Raman, Kubernetes, OKRs, Q3 roadmap, Acme Corp"
                    className={inputCls}
                  />
                </Field>
                <Toggle
                  checked={s.final_pass}
                  onChange={(v) => update({ final_pass: v })}
                  label="High-accuracy pass after each meeting"
                  hint="Re-transcribes the full recording in longer windows with beam search when you stop, then replaces the live captions. Recommended — it fixes most live-caption mistakes."
                />
                <Field label="Final pass beam size" hint="Higher is more accurate but slower. 5 is whisper's reference setting.">
                  <select value={s.final_beam_size} onChange={(e) => update({ final_beam_size: Number(e.target.value) })} className={inputCls} disabled={!s.final_pass}>
                    {[1, 2, 3, 5, 8].map((n) => (
                      <option key={n} value={n}>
                        {n === 1 ? "1 (greedy, fastest)" : n}
                      </option>
                    ))}
                  </select>
                </Field>
                <Toggle
                  checked={s.remove_echo}
                  onChange={(v) => update({ remove_echo: v })}
                  label="Remove speaker echo from my mic"
                  hint="When you're not wearing headphones, your mic also hears the other side. Duplicate lines are dropped from [Me]."
                />
                <Field label="CPU threads" hint="0 = automatic.">
                  <input type="number" min={0} max={32} value={s.threads} onChange={(e) => update({ threads: Math.max(0, Number(e.target.value) || 0) })} className={inputCls} />
                </Field>
              </>
            )}

            {section === "audio" && (
              <>
                <Toggle checked={s.capture_mic} onChange={(v) => update({ capture_mic: v })} label="Capture my microphone — [Me]" />
                <Field label="Microphone">
                  <select value={s.mic_device ?? ""} onChange={(e) => update({ mic_device: e.target.value || null })} className={inputCls} disabled={!s.capture_mic}>
                    <option value="">System default</option>
                    {devices?.inputs.map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.name}
                        {d.is_default ? " (default)" : ""}
                      </option>
                    ))}
                  </select>
                </Field>
                <Toggle checked={s.capture_system} onChange={(v) => update({ capture_system: v })} label="Capture system audio — [Others]" />
                <Field label="System audio source" hint={devices?.system_source_note}>
                  {devices && devices.system_sources.length > 0 ? (
                    <select value={s.system_device ?? ""} onChange={(e) => update({ system_device: e.target.value || null })} className={inputCls} disabled={!s.capture_system}>
                      <option value="">Default output</option>
                      {devices.system_sources.map((d) => (
                        <option key={d.id} value={d.id}>
                          {d.name}
                          {d.is_default ? " (default)" : ""}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <div className="text-[13px] text-stone-600">Entire system audio mix</div>
                  )}
                </Field>
              </>
            )}

            {section === "privacy" && (
              <>
                <div className="py-3 flex gap-3 text-xs text-stone-600 leading-relaxed">
                  <ShieldCheck size={16} className="text-emerald-600 shrink-0" />
                  Audio is captured and transcribed entirely on this computer. Transcripts, notes and summaries live in a local
                  SQLite database.
                </div>
                <Toggle
                  checked={s.keep_audio}
                  onChange={(v) => update({ keep_audio: v })}
                  label="Keep meeting audio"
                  hint="Saves each meeting as a dated audio file (e.g. “2026-12-01 14.05 — Weekly sync.wav”) and lets you re-transcribe later. Turn off to keep text only."
                />
                <Field label="Recordings folder" hint={status.recordings_dir}>
                  <div className="flex gap-2">
                    <button onClick={() => api.openRecordingsFolder().catch((e) => setError(errText(e)))} className="flex items-center gap-1.5 text-xs border border-stone-300 rounded-md px-2.5 py-1.5 hover:bg-white">
                      <FolderOpen size={13} /> Open folder
                    </button>
                    <button
                      onClick={() =>
                        api
                          .pickRecordingsFolder()
                          .then((p) => {
                            if (p) {
                              setS({ ...s, recordings_dir: p });
                              api.status().then(setStatus);
                            }
                          })
                          .catch((e) => setError(errText(e)))
                      }
                      className="text-xs border border-stone-300 rounded-md px-2.5 py-1.5 hover:bg-white"
                    >
                      Change…
                    </button>
                  </div>
                </Field>
                <Toggle
                  checked={s.hide_from_screen_share}
                  onChange={(v) => update({ hide_from_screen_share: v })}
                  label="Hide app windows from screen sharing"
                  hint="Other participants won't see the notetaker if you share your screen. Supported on Windows and macOS."
                />
                <div className="py-3 text-xs text-stone-500 leading-relaxed">
                  <b className="text-stone-700">The Potential Dropout Notetaker</b> is free for personal, educational and noncommercial use under
                  the PolyForm Noncommercial License 1.0.0, © The Potential Dropout. For a commercial license, email{" "}
                  <span className="font-medium text-stone-700 select-text">thepotentialdropout@gmail.com</span> or visit{" "}
                  <span className="font-medium text-stone-700">thepotentialdropout.com</span>.
                </div>
                <Field label="Support The Potential Dropout" hint="The Potential Dropout Notetaker is free and independently made. Support on Patreon keeps it that way.">
                  <button onClick={() => api.openSupport()} className="flex items-center gap-1.5 text-xs font-medium text-rose-700 bg-rose-50 border border-rose-200 rounded-md px-2.5 py-1.5 hover:bg-rose-100">
                    ♥ Support on Patreon
                  </button>
                </Field>
                <Field label="Data folder" hint={status.data_dir}>
                  <button onClick={() => api.openDataFolder()} className="flex items-center gap-1.5 text-xs border border-stone-300 rounded-md px-2.5 py-1.5 hover:bg-white">
                    <FolderOpen size={13} /> Open folder
                  </button>
                </Field>
              </>
            )}

            {section === "legal" && (
              <>
                <div className="my-3 rounded-lg border-2 border-amber-300 bg-amber-50 p-3.5 text-[13px] text-amber-900 leading-relaxed">
                  <b>Always get consent before recording.</b> This app doesn't add a bot to your call, so other participants are not
                  notified. Tell everyone and get their agreement before you record or transcribe. In many places, recording without
                  everyone's consent is illegal.
                </div>
                <Field label="Consent message" hint="Copied by the “Copy consent message” button while recording, to paste into the meeting chat.">
                  <textarea
                    value={s.consent_message}
                    onChange={(e) => setS({ ...s, consent_message: e.target.value })}
                    onBlur={() => update({ consent_message: s.consent_message })}
                    rows={4}
                    className={inputCls}
                  />
                </Field>
                <Field label="Documents">
                  <div className="flex flex-wrap gap-2">
                    {([
                      ["consent", "Recording consent"],
                      ["terms", "Terms of Use"],
                      ["privacy", "Privacy Policy"],
                      ["license", "License"],
                      ["notices", "Third-party notices"],
                    ] as [LegalDoc, string][]).map(([id, label]) => (
                      <button key={id} onClick={() => setViewer(id)} className="text-xs border border-stone-300 rounded-md px-2.5 py-1.5 hover:bg-white">
                        {label}
                      </button>
                    ))}
                  </div>
                </Field>
                <div className="py-3 text-xs text-stone-500 leading-relaxed">
                  {s.terms_accepted_at ? `You accepted the Terms (version ${s.terms_accepted_version}) on ${new Date(s.terms_accepted_at).toLocaleString()}. ` : ""}
                  The Potential Dropout Notetaker is provided as is, without warranty. Free for noncommercial use; commercial licenses:
                  thepotentialdropout@gmail.com · thepotentialdropout.com. Not legal advice.
                </div>
              </>
            )}

            {section === "ai" && (
              <AiSettings
                s={s}
                setS={setS}
                update={update}
                status={status}
                refreshStatus={() => api.status().then(setStatus)}
                onError={setError}
              />
            )}
            {error && <p className="text-sm text-red-600 py-3">{error}</p>}
          </div>
        </div>
      </div>
      {viewer && <LegalViewer initial={viewer} onClose={() => setViewer(null)} />}
    </div>
  );
}
