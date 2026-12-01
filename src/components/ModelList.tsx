import { useCallback, useEffect, useState } from "react";
import { Check, Download, Loader2, Trash2, X } from "lucide-react";
import { api, errText, useEvent, type DownloadProgress, type ModelStatus } from "../lib/api";

interface Props {
  selected: string;
  onSelect: (id: string) => void;
  onError: (msg: string) => void;
  compact?: boolean;
  onInstalled?: (id: string) => void;
}

function mb(bytes: number) {
  return (bytes / 1_048_576).toFixed(0);
}

export default function ModelList({ selected, onSelect, onError, compact, onInstalled }: Props) {
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [progress, setProgress] = useState<Record<string, DownloadProgress>>({});

  const refresh = useCallback(() => api.listModels().then(setModels), []);
  useEffect(() => {
    refresh();
  }, [refresh]);

  useEvent<DownloadProgress>("model-download-progress", (p) => {
    setProgress((cur) => {
      const next = { ...cur };
      if (p.done) delete next[p.id];
      else next[p.id] = p;
      return next;
    });
    if (p.done) {
      refresh();
      if (p.error && p.error !== "cancelled") onError(`Download failed: ${p.error}`);
      if (!p.error) onInstalled?.(p.id);
    }
  });

  const download = (id: string) => {
    setProgress((cur) => ({ ...cur, [id]: { id, downloaded: 0, total: 0, done: false, error: null } }));
    api.downloadModel(id).catch((e) => {
      const msg = errText(e);
      if (msg !== "cancelled") onError(msg);
    });
  };

  const shown = compact ? models.filter((m) => ["small.en", "large-v3-turbo-q5_0", "large-v3-turbo", "base.en"].includes(m.id)) : models;

  return (
    <div className="space-y-2">
      {shown.map((m) => {
        const p = progress[m.id];
        const pct = p && p.total ? p.downloaded / p.total : 0;
        const isSel = selected === m.id;
        return (
          <div
            key={m.id}
            className={`rounded-lg border px-3.5 py-3 transition-colors ${isSel && m.installed ? "border-emerald-500 bg-emerald-50/40" : "border-stone-200 bg-white"}`}
          >
            <div className="flex items-start gap-3">
              <div className="flex-1 min-w-0">
                <div className="flex items-center gap-2">
                  <span className="text-[13.5px] font-medium">{m.name}</span>
                  {m.recommended && <span className="text-[10.5px] bg-emerald-100 text-emerald-800 rounded-full px-1.5 py-0.5">Recommended</span>}
                  <span className="text-[11px] text-stone-400">{m.size_mb >= 1000 ? `${(m.size_mb / 1000).toFixed(1)} GB` : `${m.size_mb} MB`}</span>
                </div>
                <p className="text-xs text-stone-500 mt-0.5">{m.description}</p>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                {m.installed ? (
                  <>
                    {isSel ? (
                      <span className="flex items-center gap-1 text-xs text-emerald-700 font-medium px-2">
                        <Check size={13} /> In use
                      </span>
                    ) : (
                      <button onClick={() => onSelect(m.id)} className="text-xs border border-stone-300 rounded-md px-2.5 py-1 hover:bg-stone-50">
                        Use
                      </button>
                    )}
                    {!compact && !isSel && (
                      <button
                        onClick={() => api.deleteModel(m.id).then(refresh).catch((e) => onError(errText(e)))}
                        className="p-1.5 text-stone-400 hover:text-red-600"
                        title="Delete model file"
                      >
                        <Trash2 size={14} />
                      </button>
                    )}
                  </>
                ) : p ? (
                  <button onClick={() => api.cancelDownload(m.id)} className="p-1.5 text-stone-400 hover:text-stone-700" title="Cancel">
                    <X size={14} />
                  </button>
                ) : (
                  <button
                    onClick={() => download(m.id)}
                    className="flex items-center gap-1.5 text-xs bg-stone-900 text-white rounded-md px-2.5 py-1 hover:bg-stone-800"
                  >
                    <Download size={13} /> Download
                  </button>
                )}
              </div>
            </div>
            {p && (
              <div className="mt-2.5">
                <div className="h-1.5 bg-stone-200 rounded-full overflow-hidden">
                  <div className="h-full bg-emerald-500 transition-all" style={{ width: `${Math.max(2, pct * 100)}%` }} />
                </div>
                <div className="flex justify-between text-[11px] text-stone-400 mt-1">
                  <span className="flex items-center gap-1">
                    <Loader2 size={11} className="animate-spin" /> Downloading from Hugging Face
                  </span>
                  <span>{p.total ? `${mb(p.downloaded)} / ${mb(p.total)} MB` : "starting…"}</span>
                </div>
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
