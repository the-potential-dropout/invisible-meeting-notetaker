import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Copy, Check, Search, X, ArrowDown } from "lucide-react";
import { api, fmtTs, type Segment } from "../lib/api";

interface Turn {
  channel: Segment["channel"];
  start_ms: number;
  segments: Segment[];
}

function toTurns(segs: Segment[]): Turn[] {
  const turns: Turn[] = [];
  for (const s of segs) {
    const last = turns[turns.length - 1];
    // Same speaker within 20 s → same turn.
    if (last && last.channel === s.channel && s.start_ms - last.segments[last.segments.length - 1].end_ms < 20_000) {
      last.segments.push(s);
    } else {
      turns.push({ channel: s.channel, start_ms: s.start_ms, segments: [s] });
    }
  }
  return turns;
}

function Highlight({ text, q }: { text: string; q: string }) {
  if (!q) return <>{text}</>;
  const parts = text.split(new RegExp(`(${q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")})`, "gi"));
  return (
    <>
      {parts.map((p, i) =>
        p.toLowerCase() === q.toLowerCase() ? (
          <mark key={i} className="hit">
            {p}
          </mark>
        ) : (
          p
        ),
      )}
    </>
  );
}

function SegmentText({ seg, q, meetingId }: { seg: Segment; q: string; meetingId: string }) {
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(seg.text);
  useEffect(() => setText(seg.text), [seg.text]);
  if (editing) {
    return (
      <textarea
        autoFocus
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => {
          setEditing(false);
          if (text.trim() && text !== seg.text) api.updateSegment(meetingId, seg.id, text.trim());
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) (e.target as HTMLTextAreaElement).blur();
          if (e.key === "Escape") {
            setText(seg.text);
            setEditing(false);
          }
        }}
        className="w-full resize-none bg-amber-50 rounded px-1 outline-none border border-amber-200"
        rows={Math.max(1, Math.ceil(text.length / 80))}
      />
    );
  }
  return (
    <span
      onDoubleClick={() => setEditing(true)}
      title={`${fmtTs(seg.start_ms)} · double-click to correct`}
      className={`hover:bg-stone-100 rounded transition-colors ${seg.pass === "live" ? "" : ""}`}
    >
      <Highlight text={text} q={q} />{" "}
    </span>
  );
}

export default function Transcript({
  meetingId,
  segments,
  live,
  emptyHint,
}: {
  meetingId: string;
  segments: Segment[];
  live: boolean;
  emptyHint: string;
}) {
  const [q, setQ] = useState("");
  const [showSearch, setShowSearch] = useState(false);
  const [copied, setCopied] = useState(false);
  const [stick, setStick] = useState(true);
  const scroller = useRef<HTMLDivElement>(null);

  const visible = useMemo(
    () => (q ? segments.filter((s) => s.text.toLowerCase().includes(q.toLowerCase())) : segments),
    [segments, q],
  );
  const turns = useMemo(() => toTurns(visible), [visible]);
  const finalPass = segments.length > 0 && segments.every((s) => s.pass === "final");

  useLayoutEffect(() => {
    if (stick && scroller.current) scroller.current.scrollTop = scroller.current.scrollHeight;
  }, [turns, stick]);

  const onScroll = () => {
    const el = scroller.current;
    if (!el) return;
    setStick(el.scrollHeight - el.scrollTop - el.clientHeight < 60);
  };

  const copy = async () => {
    const text = toTurns(segments)
      .map((t) => `[${fmtTs(t.start_ms)}] ${t.channel === "me" ? "Me" : "Others"}: ${t.segments.map((s) => s.text).join(" ")}`)
      .join("\n");
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <section className="flex flex-col min-h-0 h-full">
      <div className="flex items-center gap-2 px-6 py-2.5 border-b border-stone-200">
        <h2 className="text-[13px] font-semibold text-stone-700">Transcript</h2>
        {live && <span className="text-[11px] text-red-600 bg-red-50 rounded-full px-2 py-0.5">Live</span>}
        {finalPass && (
          <span className="text-[11px] text-emerald-700 bg-emerald-50 rounded-full px-2 py-0.5" title="Re-transcribed with beam search over the full recording">
            High-accuracy
          </span>
        )}
        <span className="text-[11px] text-stone-400">{segments.length > 0 && `${segments.length} segments`}</span>
        <span className="flex-1" />
        {showSearch ? (
          <div className="relative">
            <input
              autoFocus
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder="Find in transcript"
              className="text-[12px] bg-white border border-stone-200 rounded-md pl-2 pr-6 py-1 outline-none focus:border-stone-400 w-48"
            />
            <button
              onClick={() => {
                setQ("");
                setShowSearch(false);
              }}
              className="absolute right-1.5 top-1/2 -translate-y-1/2 text-stone-400"
            >
              <X size={13} />
            </button>
          </div>
        ) : (
          <button onClick={() => setShowSearch(true)} className="p-1.5 rounded hover:bg-stone-100 text-stone-500" title="Find">
            <Search size={14} />
          </button>
        )}
        <button onClick={copy} disabled={!segments.length} className="p-1.5 rounded hover:bg-stone-100 text-stone-500 disabled:opacity-30" title="Copy transcript">
          {copied ? <Check size={14} /> : <Copy size={14} />}
        </button>
      </div>

      <div ref={scroller} onScroll={onScroll} className="flex-1 overflow-y-auto scroll-thin px-6 py-4 relative">
        {turns.length === 0 ? (
          <p className="text-sm text-stone-400 mt-8 text-center">{q ? "No matches." : emptyHint}</p>
        ) : (
          <div className="space-y-4 max-w-3xl">
            {turns.map((t, i) => (
              <div key={`${t.segments[0].id}-${i}`} className="grid grid-cols-[52px_1fr] gap-3">
                <div className="pt-0.5 text-right">
                  <div className="font-mono text-[11px] text-stone-400 tabular-nums">{fmtTs(t.start_ms)}</div>
                </div>
                <div>
                  <div className={`text-[11px] font-semibold uppercase tracking-wide mb-0.5 ${t.channel === "me" ? "text-me" : "text-others"}`}>
                    {t.channel === "me" ? "Me" : "Others"}
                  </div>
                  <p className="text-[14.5px] leading-relaxed text-stone-800">
                    {t.segments.map((s) => (
                      <SegmentText key={s.id} seg={s} q={q} meetingId={meetingId} />
                    ))}
                  </p>
                </div>
              </div>
            ))}
            {live && (
              <div className="grid grid-cols-[52px_1fr] gap-3">
                <div />
                <div className="flex gap-1 py-1">
                  {[0, 1, 2].map((i) => (
                    <span key={i} className="w-1.5 h-1.5 rounded-full bg-stone-300 rec-dot" style={{ animationDelay: `${i * 0.2}s` }} />
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
        {!stick && turns.length > 0 && (
          <button
            onClick={() => {
              setStick(true);
              scroller.current?.scrollTo({ top: scroller.current.scrollHeight, behavior: "smooth" });
            }}
            className="sticky bottom-2 left-full -translate-x-2 bg-stone-900 text-white rounded-full p-2 shadow-lg"
            title="Jump to latest"
          >
            <ArrowDown size={14} />
          </button>
        )}
      </div>
    </section>
  );
}
