import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

export type Channel = "me" | "others";

export interface Meeting {
  id: string;
  title: string;
  created_at: number;
  started_at: number | null;
  ended_at: number | null;
  duration_ms: number;
  notes: string;
  summary: string;
  summary_source: string;
  status: "idle" | "recording" | "paused" | "processing" | "done";
  has_audio: boolean;
  recording_path: string;
}

export interface Segment {
  id: number;
  meeting_id: string;
  channel: Channel;
  start_ms: number;
  end_ms: number;
  text: string;
  pass: "live" | "final";
}

export interface ChatMessage {
  id: number;
  role: "user" | "assistant";
  content: string;
  created_at: number;
}

export interface MeetingDetail {
  meeting: Meeting;
  segments: Segment[];
  chat: ChatMessage[];
}

export interface SearchHit {
  meeting: Meeting;
  snippet: string;
}

export interface Hardware {
  backend: string;
  gpu: boolean;
  threads: number;
  system_info: string;
}

export interface RecorderStatus {
  meeting_id: string;
  paused: boolean;
  elapsed_ms: number;
  mic_device: string | null;
  system_device: string | null;
  warnings: string[];
}

export interface Status {
  model_id: string;
  model_installed: boolean;
  any_model_installed: boolean;
  hardware: Hardware;
  recording: RecorderStatus | null;
  processing: string[];
  has_api_key: boolean;
  ai_enabled: boolean;
  ai_provider: string;
  ai_provider_name: string;
  ai_local_only: boolean;
  data_dir: string;
  recordings_dir: string;
  platform: string;
}

export interface ModelStatus {
  id: string;
  name: string;
  file: string;
  size_mb: number;
  english_only: boolean;
  description: string;
  recommended: boolean;
  installed: boolean;
}

export interface Settings {
  model_id: string;
  language: string;
  vocabulary: string;
  mic_device: string | null;
  system_device: string | null;
  capture_mic: boolean;
  capture_system: boolean;
  final_pass: boolean;
  final_beam_size: number;
  remove_echo: boolean;
  keep_audio: boolean;
  recordings_dir: string;
  threads: number;
  hide_from_screen_share: boolean;
  show_mini_recorder: boolean;
  mini_show_transcript: boolean;
  meeting_detection: boolean;
  auto_stop_when_meeting_ends: boolean;
  launch_at_login: boolean;
  terms_accepted_version: number;
  terms_accepted_at: number;
  consent_message: string;
  support_prompt_dismissed: boolean;
  support_prompt_snooze_until: number;
  ai_enabled: boolean;
  ai_provider: string;
  ai_models: Record<string, string>;
  ollama_url: string;
  openai_url: string;
  openai_key: string;
  ai_context_tokens: number;
  claude_model: string;
}

export interface DetectedProvider {
  id: string;
  name: string;
  kind: "local" | "cli" | "cloud";
  available: boolean;
  detail: string;
  models: string[];
  base_url: string | null;
  signed_in: boolean | null;
  installed: boolean;
}

export interface AiTest {
  ok: boolean;
  reply: string;
  millis: number;
}

export interface AudioDevice {
  id: string;
  name: string;
  is_default: boolean;
}

export interface DeviceList {
  inputs: AudioDevice[];
  system_sources: AudioDevice[];
  system_source_note: string;
}

export interface LevelEvent {
  me: number;
  others: number;
  elapsed_ms: number;
  paused: boolean;
}

export interface DownloadProgress {
  id: string;
  downloaded: number;
  total: number;
  done: boolean;
  error: string | null;
}

export const api = {
  status: () => invoke<Status>("get_status"),
  listModels: () => invoke<ModelStatus[]>("list_models"),
  downloadModel: (id: string) => invoke<void>("download_model", { id }),
  cancelDownload: (id: string) => invoke<void>("cancel_download", { id }),
  deleteModel: (id: string) => invoke<void>("delete_model", { id }),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  listDevices: () => invoke<DeviceList>("list_devices"),
  createMeeting: (title?: string) => invoke<Meeting>("create_meeting", { title: title ?? null }),
  listMeetings: () => invoke<Meeting[]>("list_meetings"),
  search: (query: string) => invoke<SearchHit[]>("search_meetings", { query }),
  getMeeting: (id: string) => invoke<MeetingDetail>("get_meeting", { id }),
  updateMeeting: (id: string, update: { title?: string; notes?: string; summary?: string }) =>
    invoke<void>("update_meeting", { id, update }),
  updateSegment: (meetingId: string, id: number, text: string) =>
    invoke<void>("update_segment", { meetingId, id, text }),
  deleteMeeting: (id: string) => invoke<void>("delete_meeting", { id }),
  startRecording: (meetingId: string) => invoke<void>("start_recording", { meetingId }),
  pauseRecording: (paused: boolean) => invoke<void>("pause_recording", { paused }),
  stopRecording: () => invoke<string | null>("stop_recording"),
  retranscribe: (id: string) => invoke<void>("retranscribe", { id }),
  summarizeLocal: (id: string) => invoke<string>("summarize_local", { id }),
  summarizeAi: (id: string) => invoke<string>("summarize_ai", { id }),
  detectAi: () => invoke<DetectedProvider[]>("detect_ai"),
  testAi: (provider?: string, model?: string) => invoke<AiTest>("test_ai", { provider: provider ?? null, model: model ?? null }),
  aiOpenInstall: (id: string) => invoke<void>("ai_open_install", { id }),
  aiOpenTerminal: (action: string) => invoke<string>("ai_open_terminal", { action }),
  aiStartOllama: () => invoke<void>("ai_start_ollama"),
  aiOllamaPull: (model: string) => invoke<void>("ai_ollama_pull", { model }),
  setSecret: (name: "anthropic" | "openai", key: string) => invoke<void>("set_secret", { name, key }),
  clearSecret: (name: "anthropic" | "openai") => invoke<void>("clear_secret", { name }),
  openRecordingsFolder: () => invoke<string>("open_recordings_folder"),
  revealRecording: (id: string) => invoke<void>("reveal_recording", { id }),
  pickRecordingsFolder: () => invoke<string | null>("pick_recordings_folder"),
  ask: (id: string, question: string) => invoke<ChatMessage[]>("ask_meeting", { id, question }),
  exportMarkdown: (id: string, path: string) => invoke<void>("export_markdown", { id, path }),
  showMain: () => invoke<void>("show_main"),
  openDataFolder: () => invoke<void>("open_data_folder"),
  openSupport: () => invoke<void>("open_support"),
  acceptTerms: (version: number) => invoke<void>("accept_terms", { version }),
  quitApp: () => invoke<void>("quit_app"),
  supportPromptAnswer: (never: boolean) => invoke<void>("support_prompt_answer", { never }),
};

/** Subscribe to a backend event for the lifetime of the component. */
export function useEvent<T>(name: string, handler: (payload: T) => void) {
  const ref = useRef(handler);
  ref.current = handler;
  useEffect(() => {
    let un: UnlistenFn | undefined;
    let cancelled = false;
    listen<T>(name, (e) => ref.current(e.payload)).then((fn) => {
      if (cancelled) fn();
      else un = fn;
    });
    return () => {
      cancelled = true;
      un?.();
    };
  }, [name]);
}

export function fmtTs(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const pad = (n: number) => n.toString().padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${pad(m)}:${pad(sec)}`;
}

export function fmtDate(ms: number | null): string {
  if (!ms) return "";
  return new Date(ms).toLocaleString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}

/** Map an RMS level (0..1) onto a 0..1 meter position using a dB scale. */
export function levelToMeter(rms: number): number {
  if (rms <= 0) return 0;
  const db = 20 * Math.log10(rms);
  return Math.min(1, Math.max(0, (db + 60) / 54));
}
