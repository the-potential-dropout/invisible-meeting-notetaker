import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Captions, CaptionsOff, Maximize2, Mic, Pause, Play, Square, X } from "lucide-react";
import { api, fmtTs, useEvent, type RecorderStatus, type Segment } from "../lib/api";
import { Meter, useLevels } from "./RecorderBar";
import { ConsentBanner } from "./Legal";

interface Detected {
  key: string;
  app: string;
}

interface Overlay {
  prompt: Detected | null;
  recording: RecorderStatus | null;
  show_transcript: boolean;
}

/**
 * The small always-on-top window.
 * - Meeting detected → "Record" / "Not now".
 * - Recording → timer, level meters, controls and a live transcript.
 */
export default function MiniRecorder() {
  const [ov, setOv] = useState<Overlay>({ prompt: null, recording: null, show_transcript: true });
  const [segments, setSegments] = useState<Segment[]>([]);
  const [busy, setBusy] = useState(false);
  const lv = useLevels();
  const meetingId = ov.recording?.meeting_id;
  const scroller = useRef<HTMLDivElement>(null);

  const refresh = useCallback(async () => {
    const o = await invoke<Overlay>("get_overlay");
    setOv(o);
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  // Load what's been transcribed so far when a recording starts.
  useEffect(() => {
    if (!meetingId) {
      setSegments([]);
      return;
    }
    api.getMeeting(meetingId).then((d) => setSegments(d.segments)).catch(() => {});
  }, [meetingId]);

  useEvent<{ prompt: Detected | null }>("meeting-detected", (e) => setOv((o) => ({ ...o, prompt: e.prompt })));
  useEvent<RecorderStatus | null>("recording-state", (rec) => setOv((o) => ({ ...o, recording: rec })));
  useEvent<{ meeting_id: string; segment: Segment }>("transcript-segment", ({ meeting_id, segment }) => {
    if (meeting_id === meetingId) setSegments((s) => [...s, segment].sort((a, b) => a.start_ms - b.start_ms || a.id - b.id));
  });
  useEvent<{ meeting_id: string; id: number }>("transcript-segment-removed", (e) => {
    if (e.meeting_id === meetingId) setSegments((s) => s.filter((x) => x.id !== e.id));
  });

  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = scroller.current.scrollHeight;
  }, [segments, ov.show_transcript]);

  const record = async () => {
    setBusy(true);
    try {
      await invoke("overlay_record");
      await refresh();
    } finally {
      setBusy(false);
    }
  };

  const toggleTranscript = async () => {
    const show = !ov.show_transcript;
    setOv((o) => ({ ...o, show_transcript: show }));
    await invoke("set_overlay_transcript", { show });
  };

  const rec = ov.recording;
  const paused = rec?.paused ?? lv.paused;

  if (!rec && ov.prompt) {
    const app = ov.prompt.app === "Browser meeting" ? "a browser meeting" : ov.prompt.app;
    return (
      <div data-tauri-drag-region className="h-screen w-screen flex flex-col justify-center gap-2 px-3.5 bg-stone-900/95 text-white rounded-xl select-none border border-stone-700">
        <div data-tauri-drag-region className="flex items-center gap-2">
          <span className="w-2 h-2 rounded-full bg-emerald-400 rec-dot" />
          <span data-tauri-drag-region className="text-[13px] font-medium flex-1 truncate">
            Meeting detected · {app}
          </span>
          <span className="text-[10.5px] text-stone-500 whitespace-nowrap">The Potential Dropout</span>
          <button onClick={() => invoke("overlay_dismiss")} className="p-1 rounded hover:bg-white/10 text-stone-400" title="Not now">
            <X size={14} />
          </button>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={record}
            disabled={busy}
            className="flex items-center gap-1.5 whitespace-nowrap text-[12.5px] font-semibold bg-red-600 hover:bg-red-500 rounded-full px-3.5 py-1.5 disabled:opacity-50"
          >
            <Mic size={13} /> {busy ? "Starting…" : "Record & transcribe"}
          </button>
          <button onClick={() => invoke("overlay_dismiss")} className="whitespace-nowrap text-[12px] text-stone-300 hover:text-white px-2 py-1.5">
            Not now
          </button>
        </div>
        <div data-tauri-drag-region className="text-[11px] text-amber-300/90 leading-tight">
          Only record with everyone's consent. Let them know first.
        </div>
      </div>
    );
  }

  return (
    <div className="h-screen w-screen flex flex-col bg-stone-900/95 text-white rounded-xl select-none border border-stone-700 overflow-hidden">
      <div data-tauri-drag-region className="h-[74px] shrink-0 flex items-center gap-3 px-3">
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
          <ConsentBanner compact />
          <button onClick={toggleTranscript} className="p-1.5 rounded-md hover:bg-white/10 text-stone-300" title={ov.show_transcript ? "Hide live transcript" : "Show live transcript"}>
            {ov.show_transcript ? <CaptionsOff size={14} /> : <Captions size={14} />}
          </button>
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
      {ov.show_transcript && (
        <div ref={scroller} className="flex-1 min-h-0 overflow-y-auto px-3 pb-3 space-y-1.5 border-t border-white/10 pt-2 [scrollbar-width:thin]">
          {segments.length === 0 ? (
            <p className="text-[12px] text-stone-400 pt-2">Listening… captions appear a few seconds after someone speaks.</p>
          ) : (
            segments.slice(-40).map((s) => (
              <p key={s.id} className="text-[12.5px] leading-snug">
                <span className={`font-semibold mr-1.5 ${s.channel === "me" ? "text-emerald-300" : "text-indigo-300"}`}>
                  {s.channel === "me" ? "Me" : "Others"}
                </span>
                <span className="text-stone-100">{s.text}</span>
                <span className="text-[10px] text-stone-500 ml-1.5">{fmtTs(s.start_ms)}</span>
              </p>
            ))
          )}
        </div>
      )}
    </div>
  );
}
