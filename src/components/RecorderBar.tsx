import { useRef, useState } from "react";
import { Mic, Pause, Play, Square, Loader2, AlertTriangle } from "lucide-react";
import { fmtTs, levelToMeter, useEvent, type LevelEvent, type RecorderStatus } from "../lib/api";

/** Blinking red "● REC" badge (steady amber "PAUSED" when paused). */
export function RecBadge({ paused, size = "md" }: { paused: boolean; size?: "sm" | "md" }) {
  const pad = size === "sm" ? "px-1.5 py-0.5 text-[10px] gap-1" : "px-2 py-0.5 text-[11px] gap-1.5";
  const dot = size === "sm" ? "w-2 h-2" : "w-2.5 h-2.5";
  if (paused) {
    return (
      <span className={`inline-flex items-center ${pad} rounded-full font-bold tracking-wider bg-amber-400 text-amber-950`} title="Recording paused">
        <span className={`${dot} rounded-sm bg-amber-950/80`} /> PAUSED
      </span>
    );
  }
  return (
    <span
      className={`inline-flex items-center ${pad} rounded-full font-bold tracking-wider bg-red-600 text-white rec-glow`}
      title="Recording"
      role="status"
      aria-label="Recording"
    >
      <span className={`${dot} rounded-full bg-white rec-blink`} /> REC
    </span>
  );
}

export function Meter({ label, level, color, compact }: { label: string; level: number; color: string; compact?: boolean }) {
  const peak = useRef({ v: 0, t: 0 });
  const now = performance.now();
  if (level >= peak.current.v || now - peak.current.t > 900) peak.current = { v: level, t: now };
  const bars = compact ? 12 : 20;
  const lit = Math.round(level * bars);
  const peakBar = Math.round(peak.current.v * bars);
  return (
    <div className="flex items-center gap-2" title={`${label} input level`}>
      <span className={`text-[11px] font-medium ${compact ? "w-10" : "w-12"} text-stone-500`}>{label}</span>
      <div className="flex gap-[2px] items-end h-3.5">
        {Array.from({ length: bars }, (_, i) => (
          <div
            key={i}
            className="w-[4px] rounded-[1px] transition-[background-color] duration-75"
            style={{
              height: "100%",
              backgroundColor:
                i < lit ? (i > bars * 0.85 ? "#ef4444" : color) : i === peakBar - 1 ? color : "#e7e5e4",
              opacity: i < lit || i === peakBar - 1 ? 1 : 1,
            }}
          />
        ))}
      </div>
    </div>
  );
}

export function useLevels() {
  const [lv, setLv] = useState<LevelEvent>({ me: 0, others: 0, elapsed_ms: 0, paused: false });
  const smooth = useRef({ me: 0, others: 0 });
  useEvent<LevelEvent>("audio-levels", (e) => {
    const s = smooth.current;
    const me = levelToMeter(e.me);
    const others = levelToMeter(e.others);
    // Fast attack, slow release.
    s.me = me > s.me ? me : s.me * 0.82 + me * 0.18;
    s.others = others > s.others ? others : s.others * 0.82 + others * 0.18;
    setLv({ ...e, me: s.me, others: s.others });
  });
  return lv;
}

interface Props {
  recording: RecorderStatus | null;
  isThisMeeting: boolean;
  otherRecording: boolean;
  processing: boolean;
  finalProgress: number | null;
  queued: number;
  onStart: () => void;
  onPause: (p: boolean) => void;
  onStop: () => void;
}

export default function RecorderBar({ recording, isThisMeeting, otherRecording, processing, finalProgress, queued, onStart, onPause, onStop }: Props) {
  const lv = useLevels();
  const active = recording && isThisMeeting;

  if (!active) {
    return (
      <div className="flex items-center gap-3">
        {processing ? (
          <div className="flex items-center gap-2 text-[13px] text-stone-600">
            <Loader2 size={14} className="animate-spin" />
            {finalProgress != null
              ? `High-accuracy transcription… ${Math.round(finalProgress * 100)}%`
              : "Finishing transcription…"}
            {finalProgress != null && (
              <div className="w-32 h-1.5 bg-stone-200 rounded-full overflow-hidden">
                <div className="h-full bg-emerald-500 transition-all" style={{ width: `${finalProgress * 100}%` }} />
              </div>
            )}
          </div>
        ) : (
          <button
            onClick={onStart}
            disabled={otherRecording}
            title={otherRecording ? "Another meeting is recording" : "Record (or continue recording) this meeting"}
            className="flex items-center gap-1.5 text-[13px] font-medium bg-stone-900 text-white rounded-full pl-3 pr-4 py-1.5 hover:bg-stone-800 disabled:opacity-40"
          >
            <Mic size={14} /> Record
          </button>
        )}
      </div>
    );
  }

  return (
    <div className="flex items-center gap-4 bg-white border border-stone-200 rounded-full pl-3 pr-1.5 py-1 shadow-sm">
      <div className="flex items-center gap-2">
        <RecBadge paused={recording.paused} />
        <span className="font-mono text-[13px] tabular-nums w-14">{fmtTs(lv.elapsed_ms || recording.elapsed_ms)}</span>
      </div>
      <div className="flex flex-col gap-1">
        <Meter label="Me" level={recording.paused ? 0 : lv.me} color="#059669" />
        <Meter label="Others" level={recording.paused ? 0 : lv.others} color="#4f46e5" />
      </div>
      {queued > 2 && (
        <span className="text-[11px] text-amber-700 bg-amber-50 px-2 py-0.5 rounded-full" title="Live captions are behind; nothing is lost.">
          catching up · {queued}
        </span>
      )}
      {recording.warnings.length > 0 && (
        <span className="text-amber-600" title={recording.warnings.join("\n")}>
          <AlertTriangle size={15} />
        </span>
      )}
      <div className="flex items-center gap-1">
        <button
          onClick={() => onPause(!recording.paused)}
          className="p-2 rounded-full hover:bg-stone-100 text-stone-700"
          title={recording.paused ? "Resume" : "Pause"}
        >
          {recording.paused ? <Play size={15} /> : <Pause size={15} />}
        </button>
        <button
          onClick={onStop}
          className="flex items-center gap-1.5 text-[13px] font-medium bg-red-600 text-white rounded-full px-3.5 py-1.5 hover:bg-red-700"
        >
          <Square size={11} fill="currentColor" /> Stop
        </button>
      </div>
    </div>
  );
}
