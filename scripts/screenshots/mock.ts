/**
 * A stand-in for the Tauri backend so the real UI can be rendered in a normal browser with
 * fictional demo data, for README screenshots. Not part of the app build.
 *
 *   npm run screenshots
 *
 * Scene is chosen with ?scene=… (meeting | summary | search | settings | onboarding | mini-prompt | mini-live).
 */
const params = new URLSearchParams(location.search);
const scene = params.get("scene") ?? "meeting";

const now = new Date();
const at = (dayOffset: number, h: number, m: number) => {
  const d = new Date(now);
  d.setDate(d.getDate() - dayOffset);
  d.setHours(h, m, 0, 0);
  return d.getTime();
};

type Seg = { id: number; meeting_id: string; channel: "me" | "others"; start_ms: number; end_ms: number; text: string; pass: string };

const liveLines: [("me" | "others"), number, string][] = [
  ["others", 4_000, "Okay, I think everyone's here. Let's start with where we landed on the Q3 roadmap."],
  ["me", 11_000, "Sure. The big question from last week was whether offline mode makes the cut."],
  ["others", 18_500, "Right. Engineering estimates about three weeks if we reuse the sync engine from mobile."],
  ["others", 26_000, "The risk is the migration for existing workspaces. That's where most of the unknowns are."],
  ["me", 33_500, "Could we ship it behind a flag for the beta group first and migrate in batches?"],
  ["others", 41_000, "That works. Let's go with the flag and a two-week beta, starting August fourth."],
  ["me", 48_000, "Great. I'll write up the rollout plan and share it with the team by Friday."],
  ["others", 55_500, "Can you also loop in support? They'll need the FAQ before the beta opens."],
  ["me", 62_000, "Yes, I'll draft the FAQ with Dana from support."],
  ["others", 69_000, "Next topic is pricing. Marcus, do you want to take that?"],
  ["others", 75_500, "So the proposal is to keep the free tier but cap shared notebooks at three."],
];

const interviewLines: [("me" | "others"), number, string][] = [
  ["me", 2_000, "Thanks for making time today. Could you walk me through how your team takes meeting notes now?"],
  ["others", 9_000, "Honestly, it's chaos. Someone volunteers, and the notes end up in five different places."],
  ["others", 17_000, "And nobody wants a bot joining customer calls. It makes people nervous."],
  ["me", 24_000, "That's helpful. What would make you trust an automatic notetaker?"],
  ["others", 31_000, "If the audio never left my laptop, I'd turn it on for every call."],
  ["others", 38_500, "Search is the other thing. I want to find what a customer said three months ago."],
  ["me", 46_000, "If we could share a pilot next month, would your team be open to trying it?"],
  ["others", 52_500, "Yes, send it over. I can get five people on it by the fifteenth."],
];

const toSegs = (meeting_id: string, lines: typeof liveLines, base = 1): Seg[] =>
  lines.map(([channel, start_ms, text], i) => ({
    id: base + i,
    meeting_id,
    channel,
    start_ms,
    end_ms: start_ms + 6_000,
    text,
    pass: meeting_id === "m1" ? "live" : "final",
  }));

const recording = scene === "meeting" || scene === "mini-live";

const meetings = [
  {
    id: "m1", title: "Q3 roadmap review", created_at: at(0, 10, 30), started_at: at(0, 10, 30), ended_at: null,
    duration_ms: recording ? 0 : 1_860_000, status: recording ? "recording" : "done", has_audio: true,
    recording_path: "", summary: "", summary_source: "",
    notes: "## Q3 roadmap\n\n- offline mode → flag + beta?\n- migration risk for old workspaces\n- **pricing**: free tier cap?\n\n### Follow-ups\n- rollout plan by Fri\n- FAQ w/ support",
  },
  {
    id: "m2", title: "Customer interview — Northwind", created_at: at(0, 9, 0), started_at: at(0, 9, 0), ended_at: at(0, 9, 32),
    duration_ms: 1_932_000, status: "done", has_audio: true,
    recording_path: "C:\\Users\\you\\Documents\\The Potential Dropout Notetaker\\Recordings\\2026-12-01 09.00 — Customer interview — Northwind.wav",
    notes: "- notes scattered, no bots on customer calls\n- trust = local audio\n- wants search across months\n- pilot: 5 people",
    summary_source: "ollama",
    summary: `## Enhanced Notes
- **Current process:** notes are taken by whoever volunteers and end up "in five different places".
- **Bots are a blocker:** the team won't let a meeting bot join customer calls; it makes customers nervous.
- **Trust:** they would turn a notetaker on for every call *if the audio never left the laptop*.
- **Search:** wants to find what a customer said months ago.
- **Pilot:** open to trying it next month with five people.

## Executive Summary
- Note-taking today is ad hoc and scattered across tools.
- Local-only audio is the deciding factor for adoption.
- Long-term, searchable history is the most valued feature.
- Strong buying signal: a five-person pilot by the 15th.

## Key Decisions
- Run a pilot with Northwind's team next month.

## Action Items
- [ ] Send pilot build and setup guide — owner: Me — due: next week
- [ ] Onboard five Northwind users — owner: Others — due: the 15th
- [ ] Share a short privacy explainer (audio stays local) — owner: Me`,
  },
  { id: "m3", title: "Design sync", created_at: at(1, 15, 0), started_at: at(1, 15, 0), ended_at: null, duration_ms: 2_520_000, status: "done", has_audio: false, recording_path: "", notes: "", summary: "", summary_source: "" },
  { id: "m4", title: "Hiring loop debrief", created_at: at(3, 11, 0), started_at: at(3, 11, 0), ended_at: null, duration_ms: 1_440_000, status: "done", has_audio: false, recording_path: "", notes: "", summary: "", summary_source: "" },
  { id: "m5", title: "Weekly standup", created_at: at(6, 9, 30), started_at: at(6, 9, 30), ended_at: null, duration_ms: 900_000, status: "done", has_audio: false, recording_path: "", notes: "", summary: "", summary_source: "" },
  { id: "m6", title: "Investor update prep", created_at: at(9, 16, 0), started_at: at(9, 16, 0), ended_at: null, duration_ms: 2_100_000, status: "done", has_audio: false, recording_path: "", notes: "", summary: "", summary_source: "" },
];

const segments: Record<string, Seg[]> = {
  m1: toSegs("m1", scene === "mini-live" ? liveLines : liveLines.slice(0, 10)),
  m2: toSegs("m2", interviewLines, 100),
};

const recorder = recording
  ? { meeting_id: "m1", paused: false, elapsed_ms: 81_000, mic_device: "Microphone Array", system_device: "Speakers", warnings: [] }
  : null;

const settings = {
  model_id: "large-v3-turbo-q5_0", language: "en", vocabulary: "Northwind, Q3, OKRs", mic_device: null, system_device: null,
  capture_mic: true, capture_system: true, final_pass: true, final_beam_size: 5, remove_echo: true, keep_audio: true,
  recordings_dir: "", threads: 0, hide_from_screen_share: true, show_mini_recorder: true, mini_show_transcript: true,
  meeting_detection: true, auto_stop_when_meeting_ends: true, launch_at_login: true, support_prompt_dismissed: true,
  support_prompt_snooze_until: 0, terms_accepted_version: scene === "terms" ? 0 : 1, terms_accepted_at: 0,
  consent_message: "Heads up: I'm using a notetaker app that records and transcribes this call on my computer. Is everyone okay with that?", ai_enabled: true, ai_provider: "ollama", ai_models: { ollama: "qwen3:8b" },
  ollama_url: "http://127.0.0.1:11434", openai_url: "http://127.0.0.1:1234/v1", openai_key: "", ai_context_tokens: 32768,
  claude_model: "claude-sonnet-4-6",
};

const status = {
  model_id: settings.model_id, model_installed: scene !== "onboarding", any_model_installed: scene !== "onboarding",
  hardware: { backend: "Metal GPU", gpu: true, threads: 8, system_info: "" }, recording: recorder, processing: [],
  has_api_key: false, ai_enabled: true, ai_provider: "ollama", ai_provider_name: "Ollama", ai_local_only: true,
  data_dir: "~/Library/Application Support/com.thepotentialdropout.notetaker",
  recordings_dir: "~/Documents/The Potential Dropout Notetaker/Recordings", platform: "macos",
};

const models = [
  ["base.en", "Base (English)", 142, true, "Fastest. Good for older laptops; noticeably less accurate.", false],
  ["small.en", "Small (English)", 466, true, "Best balance of speed and accuracy for English meetings.", true],
  ["medium.en", "Medium (English)", 1530, true, "More accurate on accents and jargon. Wants a GPU or a fast CPU.", false],
  ["large-v3-turbo", "Large v3 Turbo (multilingual)", 1620, false, "Highest accuracy, 99 languages. Best with GPU acceleration.", false],
  ["large-v3-turbo-q5_0", "Large v3 Turbo, quantized (multilingual)", 574, false, "Near large-v3-turbo accuracy at a third of the size and memory.", false],
  ["small", "Small (multilingual)", 466, false, "Like Small, for non-English or mixed-language meetings.", false],
].map(([id, name, size_mb, english_only, description, recommended]) => ({
  id, name, file: `ggml-${id}.bin`, size_mb, english_only, description, recommended,
  installed: scene !== "onboarding" && (id === "large-v3-turbo-q5_0" || id === "small.en"),
}));

const detected = [
  { id: "ollama", name: "Ollama", kind: "local", available: true, detail: "Running · 3 models", models: ["qwen3:8b", "gemma3:4b", "llama3.2:3b"], base_url: settings.ollama_url, signed_in: null, installed: true },
  { id: "openai_compat", name: "LM Studio / local server", kind: "local", available: false, detail: "No local server found (LM Studio, llama.cpp, Jan, vLLM)", models: [], base_url: settings.openai_url, signed_in: null, installed: false },
  { id: "claude_code", name: "Claude Code", kind: "cli", available: true, detail: "Installed · uses its own sign-in", models: [], base_url: null, signed_in: true, installed: true },
  { id: "codex", name: "Codex", kind: "cli", available: true, detail: "Installed · uses its own sign-in", models: [], base_url: null, signed_in: true, installed: true },
  { id: "gemini", name: "Gemini CLI", kind: "cli", available: false, detail: "Not found (github.com/google-gemini/gemini-cli)", models: [], base_url: null, signed_in: null, installed: false },
  { id: "claude_api", name: "Claude API", kind: "cloud", available: false, detail: "Needs an Anthropic API key", models: [], base_url: null, signed_in: null, installed: true },
  { id: "openai_api", name: "OpenAI API (GPT)", kind: "cloud", available: false, detail: "Needs an OpenAI API key", models: [], base_url: null, signed_in: null, installed: true },
];

// ---------------------------------------------------------------- event bus
const callbacks = new Map<number, (p: unknown) => void>();
const listeners = new Map<string, number[]>();
let nextId = 1;

function emit(event: string, payload: unknown) {
  for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload });
}

const handlers: Record<string, (args: any) => unknown> = {
  get_status: () => status,
  list_meetings: () => meetings,
  get_meeting: ({ id }) => ({ meeting: meetings.find((m) => m.id === id), segments: segments[id] ?? [], chat: [] }),
  search_meetings: ({ query }) =>
    query.toLowerCase().startsWith("pilot")
      ? [
          { meeting: meetings[1], snippet: "If we could share a \u0001pilot\u0002 next month, would your team be open to trying it? Yes, send it over…" },
          { meeting: meetings[3], snippet: "…agreed to run a short \u0001pilot\u0002 of the new interview rubric before Q3 hiring…" },
          { meeting: meetings[5], snippet: "…highlight the \u0001pilot\u0002 results from two design partners in the update…" },
        ]
      : [],
  get_settings: () => settings,
  save_settings: () => null,
  list_models: () => models,
  list_devices: () => ({
    inputs: [{ id: "mic", name: "MacBook Pro Microphone", is_default: true }],
    system_sources: [],
    system_source_note: "Captured with ScreenCaptureKit (needs Screen & System Audio Recording permission).",
  }),
  detect_ai: () => detected,
  test_ai: () => new Promise((r) => setTimeout(() => r({ ok: true, reply: "Hello! I'm Qwen3 8B, running locally through Ollama.", millis: 1840 }), 300)),
  get_overlay: () => ({
    prompt: scene === "mini-prompt" ? { key: "zoom.us", app: "Zoom" } : null,
    recording: recorder,
    show_transcript: true,
  }),
  "plugin:event|listen": ({ event, handler }) => {
    const list = listeners.get(event) ?? [];
    list.push(handler);
    listeners.set(event, list);
    if (event === "navigate-meeting" && (scene === "meeting" || scene === "summary")) {
      setTimeout(() => emit("navigate-meeting", scene === "summary" ? "m2" : "m1"), 30);
    }
    return handler;
  },
  "plugin:event|unlisten": () => null,
};

(window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
(window as any).__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
  transformCallback(cb: (p: unknown) => void) {
    const id = nextId++;
    callbacks.set(id, cb);
    return id;
  },
  unregisterCallback(id: number) {
    callbacks.delete(id);
  },
  async invoke(cmd: string, args: any) {
    const h = handlers[cmd];
    return h ? h(args ?? {}) : null;
  },
  convertFileSrc: (p: string) => p,
};

// Animate the level meters while "recording".
if (recording) {
  let t = 0;
  setInterval(() => {
    t += 1;
    const me = 0.02 + 0.05 * Math.abs(Math.sin(t / 3));
    const others = 0.06 + 0.12 * Math.abs(Math.sin(t / 2 + 1));
    emit("audio-levels", { me, others, elapsed_ms: 81_000 + t * 66, paused: false });
  }, 66);
}

export {};
