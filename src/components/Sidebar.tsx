import { useEffect, useMemo, useState } from "react";
import { Mic, Plus, Search, Settings as Gear, Cpu, Zap, X, FolderOpen, Heart } from "lucide-react";
import { api, fmtTs, type Meeting, type SearchHit, type Status } from "../lib/api";

interface Props {
  meetings: Meeting[];
  selected: string | null;
  status: Status;
  onSelect: (id: string) => void;
  onNew: () => void;
  onRecordNew: () => void;
  onSettings: () => void;
}

function dayBucket(ms: number): string {
  const d = new Date(ms);
  const today = new Date();
  const start = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((start(today) - start(d)) / 86_400_000);
  if (diff <= 0) return "Today";
  if (diff === 1) return "Yesterday";
  if (diff < 7) return d.toLocaleDateString(undefined, { weekday: "long" });
  if (d.getFullYear() === today.getFullYear()) return d.toLocaleDateString(undefined, { month: "long", day: "numeric" });
  return d.toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });
}

/** Render an FTS snippet with \u0001…\u0002 match markers as highlighted text. */
export function Snippet({ text }: { text: string }) {
  const parts: React.ReactNode[] = [];
  let rest = text;
  let key = 0;
  while (rest.length) {
    const a = rest.indexOf("\u0001");
    if (a < 0) {
      parts.push(rest);
      break;
    }
    const b = rest.indexOf("\u0002", a);
    parts.push(rest.slice(0, a));
    parts.push(
      <mark key={key++} className="hit">
        {rest.slice(a + 1, b < 0 ? undefined : b)}
      </mark>,
    );
    rest = b < 0 ? "" : rest.slice(b + 1);
  }
  return <>{parts}</>;
}

export default function Sidebar({ meetings, selected, status, onSelect, onNew, onRecordNew, onSettings }: Props) {
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<SearchHit[] | null>(null);

  useEffect(() => {
    const q = query.trim();
    if (!q) {
      setHits(null);
      return;
    }
    const t = setTimeout(() => api.search(q).then(setHits).catch(() => setHits([])), 120);
    return () => clearTimeout(t);
  }, [query, meetings]);

  const groups = useMemo(() => {
    const g: { label: string; items: Meeting[] }[] = [];
    for (const m of meetings) {
      const label = dayBucket(m.started_at ?? m.created_at);
      const last = g[g.length - 1];
      if (last && last.label === label) last.items.push(m);
      else g.push({ label, items: [m] });
    }
    return g;
  }, [meetings]);

  const recordingId = status.recording?.meeting_id;

  const item = (m: Meeting, snippet?: string) => (
    <button
      key={m.id}
      onClick={() => onSelect(m.id)}
      className={`w-full text-left px-3 py-2 rounded-md transition-colors ${
        selected === m.id ? "bg-stone-200/80" : "hover:bg-stone-100"
      }`}
    >
      <div className="flex items-center gap-2">
        {recordingId === m.id && <span className={`w-2.5 h-2.5 rounded-full shrink-0 ${status.recording?.paused ? "bg-amber-400" : "bg-red-500 rec-blink"}`} />}
        {m.status === "processing" && recordingId !== m.id && (
          <span className="w-2 h-2 rounded-full bg-amber-400 rec-dot shrink-0" title="Transcribing" />
        )}
        <span className="text-[13px] font-medium truncate flex-1">{m.title}</span>
      </div>
      {snippet ? (
        <div className="text-xs text-stone-500 mt-0.5 line-clamp-2">
          <Snippet text={snippet} />
        </div>
      ) : (
        <div className="text-xs text-stone-400 mt-0.5">
          {new Date(m.started_at ?? m.created_at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}
          {m.duration_ms > 0 && ` · ${fmtTs(m.duration_ms)}`}
        </div>
      )}
    </button>
  );

  return (
    <aside className="w-72 shrink-0 border-r border-stone-200 bg-stone-50/80 flex flex-col">
      <div className="px-4 pt-4 pb-3">
        <div className="flex items-center gap-2 mb-3">
          <div className="w-6 h-6 rounded-md bg-stone-900 grid place-items-center">
            <div className="w-2.5 h-2.5 rounded-sm bg-emerald-400" />
          </div>
          <span className="leading-tight">
            <span className="block font-semibold text-[13.5px] tracking-tight">The Potential Dropout</span>
            <span className="block text-[11px] text-stone-400">Notetaker</span>
          </span>
        </div>
        {status.recording && (
          <button
            onClick={() => onSelect(status.recording!.meeting_id)}
            className={`w-full mb-2 flex items-center justify-center gap-2 text-[13px] font-semibold rounded-md py-2 ${
              status.recording.paused ? "bg-amber-100 text-amber-900 border border-amber-300" : "bg-red-600 text-white rec-glow"
            }`}
            title="Go to the meeting being recorded"
          >
            {status.recording.paused ? (
              <>
                <span className="w-2.5 h-2.5 rounded-sm bg-amber-600" /> Recording paused
              </>
            ) : (
              <>
                <span className="w-2.5 h-2.5 rounded-full bg-white rec-blink" /> Recording…
              </>
            )}
          </button>
        )}
        <div className="flex gap-2">
          <button
            onClick={onRecordNew}
            disabled={!!status.recording}
            className="flex-1 flex items-center justify-center gap-1.5 text-[13px] font-medium bg-stone-900 text-white rounded-md py-2 hover:bg-stone-800 disabled:opacity-40"
          >
            <Mic size={14} /> Record
          </button>
          <button
            onClick={onNew}
            title="New meeting (no recording)"
            className="px-3 rounded-md border border-stone-300 hover:bg-white text-stone-600"
          >
            <Plus size={15} />
          </button>
        </div>
        <div className="relative mt-3">
          <Search size={14} className="absolute left-2.5 top-1/2 -translate-y-1/2 text-stone-400" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search all transcripts"
            className="w-full bg-white border border-stone-200 rounded-md pl-8 pr-7 py-1.5 text-[13px] outline-none focus:border-stone-400"
          />
          {query && (
            <button onClick={() => setQuery("")} className="absolute right-2 top-1/2 -translate-y-1/2 text-stone-400">
              <X size={14} />
            </button>
          )}
        </div>
      </div>

      <nav className="flex-1 overflow-y-auto scroll-thin px-2 pb-4">
        {hits ? (
          hits.length === 0 ? (
            <p className="text-xs text-stone-400 px-3 py-4">No matches.</p>
          ) : (
            <>
              <div className="text-[11px] uppercase tracking-wide text-stone-400 px-3 pt-2 pb-1">
                {hits.length} result{hits.length === 1 ? "" : "s"}
              </div>
              {hits.map((h) => item(h.meeting, h.snippet))}
            </>
          )
        ) : meetings.length === 0 ? (
          <p className="text-xs text-stone-400 px-3 py-4">Your meetings will appear here.</p>
        ) : (
          groups.map((g) => (
            <div key={g.label} className="mb-2">
              <div className="text-[11px] uppercase tracking-wide text-stone-400 px-3 pt-2 pb-1">{g.label}</div>
              {g.items.map((m) => item(m))}
            </div>
          ))
        )}
      </nav>

      <div className="px-3 pb-2">
        <button
          onClick={() => api.openSupport().catch(() => {})}
          className="w-full flex items-center justify-center gap-1.5 text-[12.5px] font-medium text-rose-700 bg-rose-50 hover:bg-rose-100 border border-rose-200 rounded-md py-1.5"
          title="Support The Potential Dropout on Patreon"
        >
          <Heart size={13} fill="currentColor" /> Support on Patreon
        </button>
      </div>
      <div className="border-t border-stone-200 px-3 py-2.5 flex items-center gap-2">
        <span
          title={status.hardware.system_info}
          className={`flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full ${
            status.hardware.gpu ? "bg-emerald-50 text-emerald-700" : "bg-stone-100 text-stone-600"
          }`}
        >
          {status.hardware.gpu ? <Zap size={11} /> : <Cpu size={11} />}
          {status.hardware.gpu ? `${status.hardware.backend} active` : `CPU mode · ${status.hardware.threads} threads`}
        </span>
        <span className="flex-1" />
        <button
          onClick={() => api.openRecordingsFolder().catch(() => {})}
          className="flex items-center gap-1 text-[11.5px] px-2 py-1 rounded-md hover:bg-stone-200 text-stone-600"
          title={`Open the recordings folder
${status.recordings_dir}`}
        >
          <FolderOpen size={14} /> Recordings
        </button>
        <button onClick={onSettings} className="p-1.5 rounded-md hover:bg-stone-200 text-stone-500" title="Settings">
          <Gear size={16} />
        </button>
      </div>
    </aside>
  );
}
