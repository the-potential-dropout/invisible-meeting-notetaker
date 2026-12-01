import { useState } from "react";
import { Cpu, ShieldCheck, Zap } from "lucide-react";
import { api, type Status } from "../lib/api";
import ModelList from "./ModelList";

export default function Onboarding({ status, onDone }: { status: Status; onDone: () => void }) {
  const [error, setError] = useState<string | null>(null);

  const installed = async (id: string) => {
    const s = await api.getSettings();
    await api.saveSettings({ ...s, model_id: id, language: id.endsWith(".en") ? "en" : s.language });
    onDone();
  };

  const hw = status.hardware;
  const permissionHint =
    status.platform === "macos"
      ? "macOS will ask for Microphone and Screen & System Audio Recording permission the first time you record."
      : status.platform === "linux"
        ? "System audio is read from your PulseAudio/PipeWire monitor source (install pulseaudio-utils if it's missing)."
        : "System audio is captured with WASAPI loopback — no drivers or virtual cables needed.";

  return (
    <div className="h-full overflow-y-auto scroll-thin">
      <div className="max-w-xl mx-auto px-6 py-12">
        <div className="w-10 h-10 rounded-xl bg-stone-900 grid place-items-center mb-6">
          <div className="w-4 h-4 rounded bg-emerald-400" />
        </div>
        <div className="text-xs font-medium text-stone-500 mb-1">The Potential Dropout Notetaker</div>
        <h1 className="text-2xl font-semibold tracking-tight">Set up local transcription</h1>
        <p className="text-sm text-stone-500 mt-2 leading-relaxed">
          Meetings are transcribed on this computer with whisper.cpp. Pick a speech model to download once — after that,
          everything works offline.
        </p>

        <div className="flex items-center gap-2 mt-5">
          <span
            className={`inline-flex items-center gap-1.5 text-xs px-2.5 py-1 rounded-full ${hw.gpu ? "bg-emerald-50 text-emerald-700" : "bg-stone-100 text-stone-600"}`}
            title={hw.system_info}
          >
            {hw.gpu ? <Zap size={12} /> : <Cpu size={12} />}
            {hw.gpu ? `${hw.backend} active` : `CPU mode · ${hw.threads} threads`}
          </span>
          {!hw.gpu && <span className="text-xs text-stone-400">Small is the best pick for CPU-only machines.</span>}
        </div>

        <div className="mt-6">
          <ModelList selected={status.model_id} onSelect={installed} onError={setError} compact onInstalled={installed} />
        </div>

        {error && <p className="text-sm text-red-600 mt-4">{error}</p>}

        <p className="mt-6 text-[11px] text-stone-400 leading-relaxed">
          The Potential Dropout Notetaker is free for noncommercial use. For a commercial license, email thepotentialdropout@gmail.com or visit thepotentialdropout.com.
        </p>

        <div className="mt-8 rounded-lg bg-white border border-stone-200 p-4 text-xs text-stone-500 leading-relaxed flex gap-3">
          <ShieldCheck size={16} className="text-emerald-600 shrink-0 mt-0.5" />
          <div>
            Audio never leaves this computer. Summaries with Claude are optional and off by default; when enabled they send
            text only. {permissionHint}
          </div>
        </div>
      </div>
    </div>
  );
}
