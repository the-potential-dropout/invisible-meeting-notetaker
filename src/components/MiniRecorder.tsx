import { useEffect, useState } from "react";
import { Maximize2, Pause, Play, Square } from "lucide-react";
import { api, fmtTs, useEvent, type RecorderStatus } from "../lib/api";
import { Meter, useLevels } from "./RecorderBar";

/** Floating always-on-top recorder shown while a meeting is being recorded. */
export default function MiniRecorder() {
  const [rec, setRec] = useState<RecorderStatus | null>(null);
  const lv = useLevels();

  useEffect(() => {
    api.status().then((s) => setRec(s.recording));
  }, []);
  useEvent<RecorderStatus | null>("recording-state", setRec);

  const paused = rec?.paused ?? lv.paused;

  return (
    <div
      data-tauri-drag-region
      className="h-screen w-screen flex items-center gap-3 px-3 bg-stone-900/95 text-white rounded-xl select-none border border-stone-700"
    >
      <div data-tauri-drag-region className="flex items-center gap-2">
        <span className={`w-2.5 h-2.5 rounded-full ${paused ? "bg-amber-400" : "bg-red-500 rec-dot"}`} />
        <span data-tauri-drag-region className="font-mono text-[13px] tabular-nums w-12">
          {fmtTs(lv.elapsed_ms || rec?.elapsed_ms || 0)}
        </span>
      </div>
      <div data-tauri-drag-region className="flex flex-col gap-1 [&_span]:text-stone-300">
        <Meter label="Me" level={paused ? 0 : lv.me} color="#34d399" compact />
        <Meter label="Others" level={paused ? 0 : lv.others} color="#818cf8" compact />
      </div>
      <div className="flex items-center gap-0.5 ml-auto">
        <button onClick={() => api.pauseRecording(!paused)} className="p-1.5 rounded-md hover:bg-white/10" title={paused ? "Resume" : "Pause"}>
          {paused ? <Play size={14} /> : <Pause size={14} />}
        </button>
        <button onClick={() => api.stopRecording()} className="p-1.5 rounded-md hover:bg-white/10 text-red-400" title="Stop">
          <Square size={13} fill="currentColor" />
        </button>
        <button onClick={() => api.showMain()} className="p-1.5 rounded-md hover:bg-white/10 text-stone-300" title="Open notetaker">
          <Maximize2 size={13} />
        </button>
      </div>
    </div>
  );
}
