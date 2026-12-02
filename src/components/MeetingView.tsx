import { useCallback, useEffect, useRef, useState } from "react";
import { save, ask as confirmDialog } from "@tauri-apps/plugin-dialog";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { Download, Trash2, RotateCcw, FileAudio, Sparkles, FileText, MessageSquare, NotebookPen, Eye, Pencil, Send, Loader2, Lock } from "lucide-react";
import { api, errText, fmtDate, fmtTs, useEvent, type ChatMessage, type MeetingDetail, type Segment, type Status } from "../lib/api";
import RecorderBar from "./RecorderBar";
import { ConsentBanner } from "./Legal";
import Transcript from "./Transcript";

interface Props {
  id: string;
  status: Status;
  onError: (msg: string) => void;
  onChanged: () => void;
  onDeleted: () => void;
  onStatusChange: () => void;
}

type Tab = "notes" | "summary" | "ask";

const SOURCE_NAMES: Record<string, string> = {
  claude: "Claude",
  claude_api: "Claude API",
  claude_code: "Claude Code",
  codex: "Codex",
  gemini: "Gemini CLI",
  ollama: "Ollama",
  openai_compat: "a local model",
};

function Md({ children }: { children: string }) {
  return (
    <div className="md">
      <ReactMarkdown remarkPlugins={[remarkGfm]}>{children}</ReactMarkdown>
    </div>
  );
}

export default function MeetingView({ id, status, onError, onChanged, onDeleted, onStatusChange }: Props) {
  const [detail, setDetail] = useState<MeetingDetail | null>(null);
  const [title, setTitle] = useState("");
  const [notes, setNotes] = useState("");
  const [preview, setPreview] = useState(false);
  const [tab, setTab] = useState<Tab>("notes");
  const [busy, setBusy] = useState<string | null>(null);
  const [finalProgress, setFinalProgress] = useState<number | null>(null);
  const [queued, setQueued] = useState(0);
  const [question, setQuestion] = useState("");
  const saveTimer = useRef<number | undefined>(undefined);

  const load = useCallback(async () => {
    try {
      const d = await api.getMeeting(id);
      setDetail(d);
      setTitle(d.meeting.title);
      setNotes((cur) => (cur === "" ? d.meeting.notes : cur));
    } catch (e) {
      onError(errText(e));
    }
  }, [id, onError]);

  useEffect(() => {
    setNotes("");
    load();
  }, [load]);

  // Flush pending notes on unmount.
  const notesRef = useRef(notes);
  notesRef.current = notes;
  useEffect(
    () => () => {
      if (saveTimer.current) {
        clearTimeout(saveTimer.current);
        api.updateMeeting(id, { notes: notesRef.current });
      }
    },
    [id],
  );

  useEvent<{ meeting_id: string; segment: Segment }>("transcript-segment", ({ meeting_id, segment }) => {
    if (meeting_id !== id) return;
    setDetail((d) => (d ? { ...d, segments: [...d.segments, segment].sort((a, b) => a.start_ms - b.start_ms || a.id - b.id) } : d));
  });
  useEvent<{ meeting_id: string; id: number }>("transcript-segment-removed", (e) => {
    if (e.meeting_id !== id) return;
    setDetail((d) => (d ? { ...d, segments: d.segments.filter((s) => s.id !== e.id) } : d));
  });
  useEvent<{ meeting_id: string }>("transcript-replaced", (e) => {
    if (e.meeting_id === id) load();
  });
  useEvent<{ meeting_id: string }>("meeting-updated", (e) => {
    if (e.meeting_id === id) {
      load();
      setFinalProgress(null);
    }
  });
  useEvent<{ meeting_id: string; progress: number }>("final-pass-progress", (e) => {
    if (e.meeting_id === id) setFinalProgress(e.progress);
  });
  useEvent<{ queued: number }>("transcription-lag", (e) => setQueued(e.queued));

  if (!detail) return <div className="p-8 text-sm text-stone-400">Loading…</div>;
  const m = detail.meeting;
  const rec = status.recording;
  const isRecordingHere = rec?.meeting_id === id;
  const processing = status.processing.includes(id) || m.status === "processing";
  const aiOn = status.ai_enabled;

  const onNotes = (v: string) => {
    setNotes(v);
    clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      saveTimer.current = undefined;
      api.updateMeeting(id, { notes: v }).catch((e) => onError(errText(e)));
    }, 500);
  };

  const commitTitle = () => {
    const t = title.trim() || m.title;
    setTitle(t);
    if (t !== m.title) api.updateMeeting(id, { title: t }).then(onChanged);
  };

  const run = async (label: string, fn: () => Promise<unknown>) => {
    setBusy(label);
    try {
      await fn();
    } catch (e) {
      onError(errText(e));
    } finally {
      setBusy(null);
    }
  };

  const start = () => run("start", async () => { await api.startRecording(id); onStatusChange(); });
  const stop = () => run("stop", async () => { await api.stopRecording(); onStatusChange(); load(); });
  const pause = (p: boolean) => run("pause", async () => { await api.pauseRecording(p); onStatusChange(); });

  const summarize = (kind: "local" | "ai") =>
    run(kind, async () => {
      if (saveTimer.current) {
        clearTimeout(saveTimer.current);
        saveTimer.current = undefined;
        await api.updateMeeting(id, { notes });
      }
      const md = kind === "local" ? await api.summarizeLocal(id) : await api.summarizeAi(id);
      setDetail((d) => (d ? { ...d, meeting: { ...d.meeting, summary: md, summary_source: kind === "local" ? "local" : status.ai_provider } } : d));
      setTab("summary");
      onChanged();
    });

  const exportMd = () =>
    run("export", async () => {
      const safe = m.title.replace(/[\\/:*?"<>|]+/g, "-");
      const path = await save({ defaultPath: `${safe}.md`, filters: [{ name: "Markdown", extensions: ["md"] }] });
      if (path) await api.exportMarkdown(id, path);
    });

  const remove = async () => {
    const ok = await confirmDialog(`Delete "${m.title}", its transcript${m.recording_path.trim() ? " and its recording" : ""}? This can't be undone.`, { title: "Delete meeting", kind: "warning" });
    if (ok) run("delete", async () => { await api.deleteMeeting(id); onDeleted(); });
  };

  const sendQuestion = () => {
    const q = question.trim();
    if (!q) return;
    setQuestion("");
    const optimistic: ChatMessage = { id: -Date.now(), role: "user", content: q, created_at: Date.now() };
    setDetail((d) => (d ? { ...d, chat: [...d.chat, optimistic] } : d));
    run("ask", async () => {
      try {
        const chat = await api.ask(id, q);
        setDetail((d) => (d ? { ...d, chat } : d));
      } catch (e) {
        setDetail((d) => (d ? { ...d, chat: d.chat.filter((c) => c.id !== optimistic.id) } : d));
        setQuestion(q);
        throw e;
      }
    });
  };

  const tabBtn = (t: Tab, icon: React.ReactNode, label: string) => (
    <button
      onClick={() => setTab(t)}
      className={`flex items-center gap-1.5 text-[12.5px] px-2.5 py-1 rounded-md ${tab === t ? "bg-stone-900 text-white" : "text-stone-600 hover:bg-stone-100"}`}
    >
      {icon}
      {label}
    </button>
  );

  return (
    <div className="flex flex-col h-full min-h-0">
      <header className="px-6 pt-5 pb-3 border-b border-stone-200 bg-white/60">
        <div className="flex items-start gap-4">
          <div className="flex-1 min-w-0">
            <input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              onBlur={commitTitle}
              onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
              className="w-full text-[22px] font-semibold tracking-tight bg-transparent outline-none"
            />
            <div className="text-xs text-stone-400 mt-0.5">
              {fmtDate(m.started_at ?? m.created_at)}
              {m.duration_ms > 0 && ` · ${fmtTs(m.duration_ms)}`}
              {m.has_audio && " · audio kept locally"}
            </div>
          </div>
          <div className="flex items-center gap-1 pt-1">
            {m.has_audio && !isRecordingHere && (
              <button
                onClick={() => run("retranscribe", () => api.retranscribe(id))}
                disabled={processing}
                className="p-2 rounded-md hover:bg-stone-100 text-stone-500 disabled:opacity-30"
                title="Re-run the high-accuracy transcription (uses the current model)"
              >
                <RotateCcw size={16} />
              </button>
            )}
            {m.recording_path.trim() && !isRecordingHere && (
              <button
                onClick={() => run("reveal", () => api.revealRecording(id))}
                className="flex items-center gap-1.5 text-[12.5px] px-2.5 py-1.5 rounded-md hover:bg-stone-100 text-stone-600"
                title={m.recording_path.split("\n")[0]}
              >
                <FileAudio size={15} /> Show recording
              </button>
            )}
            <button onClick={exportMd} className="p-2 rounded-md hover:bg-stone-100 text-stone-500" title="Export as Markdown">
              <Download size={16} />
            </button>
            <button onClick={remove} disabled={isRecordingHere} className="p-2 rounded-md hover:bg-red-50 hover:text-red-600 text-stone-500 disabled:opacity-30" title="Delete">
              <Trash2 size={16} />
            </button>
          </div>
        </div>
        <div className="mt-3">
          <RecorderBar
            recording={rec}
            isThisMeeting={isRecordingHere}
            otherRecording={!!rec && !isRecordingHere}
            processing={processing && !isRecordingHere}
            finalProgress={finalProgress}
            queued={queued}
            onStart={start}
            onPause={pause}
            onStop={stop}
          />
          {isRecordingHere && <ConsentBanner />}
        </div>
      </header>

      <div className="flex-1 min-h-0 grid grid-cols-[minmax(0,1.35fr)_minmax(340px,1fr)]">
        <div className="min-h-0 border-r border-stone-200 bg-white">
          <Transcript
            meetingId={id}
            segments={detail.segments}
            live={isRecordingHere && !rec?.paused}
            emptyHint={isRecordingHere ? "Listening… captions appear a few seconds after someone speaks." : "No transcript yet. Press Record to start."}
          />
        </div>

        <div className="min-h-0 flex flex-col">
          <div className="flex items-center gap-1 px-4 py-2 border-b border-stone-200">
            {tabBtn("notes", <NotebookPen size={13} />, "My notes")}
            {tabBtn("summary", <FileText size={13} />, "Summary")}
            {aiOn && tabBtn("ask", <MessageSquare size={13} />, "Ask")}
            <span className="flex-1" />
            {tab === "notes" && (
              <button onClick={() => setPreview((p) => !p)} className="p-1.5 rounded hover:bg-stone-100 text-stone-500" title={preview ? "Edit" : "Preview"}>
                {preview ? <Pencil size={14} /> : <Eye size={14} />}
              </button>
            )}
          </div>

          {tab === "notes" && (
            <div className="flex-1 min-h-0 overflow-y-auto scroll-thin">
              {preview ? (
                <div className="px-5 py-4">{notes.trim() ? <Md>{notes}</Md> : <p className="text-sm text-stone-400">Nothing written yet.</p>}</div>
              ) : (
                <textarea
                  value={notes}
                  onChange={(e) => onNotes(e.target.value)}
                  placeholder={"Jot rough notes in Markdown while you talk…\n\n- decisions\n- follow-ups\n- names, numbers"}
                  className="w-full h-full resize-none px-5 py-4 text-[14px] leading-relaxed font-mono bg-transparent outline-none placeholder:text-stone-300"
                  spellCheck
                />
              )}
            </div>
          )}

          {tab === "summary" && (
            <div className="flex-1 min-h-0 overflow-y-auto scroll-thin px-5 py-4">
              <div className="flex flex-wrap gap-2 mb-4">
                <button
                  onClick={() => summarize("local")}
                  disabled={!!busy || !detail.segments.length}
                  className="flex items-center gap-1.5 text-[12.5px] border border-stone-300 rounded-md px-3 py-1.5 hover:bg-white disabled:opacity-40"
                  title="Extractive summary computed on this computer. Nothing is sent anywhere."
                >
                  {busy === "local" ? <Loader2 size={13} className="animate-spin" /> : <Lock size={13} />}
                  Local summary
                </button>
                <button
                  onClick={() => summarize("ai")}
                  disabled={!!busy || !aiOn || (!detail.segments.length && !notes.trim())}
                  className="flex items-center gap-1.5 text-[12.5px] bg-stone-900 text-white rounded-md px-3 py-1.5 hover:bg-stone-800 disabled:opacity-40"
                  title={
                    !aiOn
                      ? "Optional: turn on AI in Settings"
                      : status.ai_local_only
                        ? `Runs on this computer with ${status.ai_provider_name}. Nothing leaves your machine.`
                        : `Sends your notes and transcript text (never audio) to ${status.ai_provider_name}`
                  }
                >
                  {busy === "ai" ? <Loader2 size={13} className="animate-spin" /> : <Sparkles size={13} />}
                  {aiOn ? `Enhance with ${status.ai_provider_name}` : "Enhance with AI"}
                </button>
              </div>
              {!aiOn && (
                <p className="text-xs text-stone-400 mb-4">
                  AI enhancement is optional and off. Turn it on in Settings → AI to use a local model (Ollama, LM Studio…), an AI app
                  already on this computer (Claude Code, Codex, Gemini CLI) or the Claude API.
                </p>
              )}
              {m.summary ? (
                <>
                  <div className="text-[11px] text-stone-400 mb-2">
                    {m.summary_source === "local" ? "Generated locally" : m.summary_source === "edited" ? "Edited" : m.summary_source ? `Enhanced with ${SOURCE_NAMES[m.summary_source] ?? m.summary_source}` : ""}
                  </div>
                  <Md>{m.summary}</Md>
                </>
              ) : (
                <p className="text-sm text-stone-400">No summary yet. Summaries are optional — the transcript is always kept in full.</p>
              )}
            </div>
          )}

          {tab === "ask" && aiOn && (
            <div className="flex-1 min-h-0 flex flex-col">
              <div className="flex-1 min-h-0 overflow-y-auto scroll-thin px-5 py-4 space-y-3">
                {detail.chat.length === 0 && (
                  <p className="text-sm text-stone-400">Ask anything about this meeting — answers are grounded in its transcript.</p>
                )}
                {detail.chat.map((c) =>
                  c.role === "user" ? (
                    <div key={c.id} className="ml-8 bg-stone-900 text-white text-[13.5px] rounded-lg rounded-br-sm px-3 py-2 w-fit max-w-full ml-auto">
                      {c.content}
                    </div>
                  ) : (
                    <div key={c.id} className="bg-white border border-stone-200 rounded-lg px-3 py-2">
                      <Md>{c.content}</Md>
                    </div>
                  ),
                )}
                {busy === "ask" && (
                  <div className="text-stone-400 text-sm flex items-center gap-2">
                    <Loader2 size={13} className="animate-spin" /> Thinking…
                  </div>
                )}
              </div>
              <div className="p-3 border-t border-stone-200 flex gap-2">
                <input
                  value={question}
                  onChange={(e) => setQuestion(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && sendQuestion()}
                  placeholder="What did we decide about…?"
                  className="flex-1 text-[13px] bg-white border border-stone-200 rounded-md px-3 py-2 outline-none focus:border-stone-400"
                />
                <button onClick={sendQuestion} disabled={!question.trim() || busy === "ask"} className="px-3 rounded-md bg-stone-900 text-white disabled:opacity-40">
                  <Send size={14} />
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
