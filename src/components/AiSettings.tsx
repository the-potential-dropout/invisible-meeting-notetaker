import { useCallback, useEffect, useState } from "react";
import { Check, CircleAlert, Cloud, HardDrive, KeyRound, Loader2, Monitor, RefreshCw, Zap } from "lucide-react";
import { api, errText, type AiTest, type DetectedProvider, type Settings, type Status } from "../lib/api";

interface Props {
  s: Settings;
  setS: (s: Settings) => void;
  update: (patch: Partial<Settings>) => void;
  status: Status;
  refreshStatus: () => void;
  onError: (msg: string) => void;
}

const inputCls = "w-full text-[13px] bg-white border border-stone-300 rounded-md px-2.5 py-1.5 outline-none focus:border-stone-500";

const GROUPS: { kind: DetectedProvider["kind"]; title: string; icon: React.ReactNode; note: string }[] = [
  {
    kind: "local",
    title: "Open-source models on this computer",
    icon: <HardDrive size={14} />,
    note: "Qwen, Gemma, Llama, Mistral, DeepSeek… Text never leaves your machine.",
  },
  {
    kind: "cli",
    title: "AI apps installed on this computer",
    icon: <Monitor size={14} />,
    note: "Uses the app's own sign-in and plan. No API key. Text is sent to that app's provider.",
  },
  {
    kind: "cloud",
    title: "Cloud API",
    icon: <Cloud size={14} />,
    note: "Pay-as-you-go with your own API key.",
  },
];

const MODEL_HINTS: Record<string, string> = {
  claude_code: "e.g. sonnet, opus, haiku — leave empty for Claude Code's default",
  codex: "a model your ChatGPT plan includes — leave empty for Codex's default",
  gemini: "e.g. gemini-2.5-pro — leave empty for the default",
};

export default function AiSettings({ s, setS, update, status, refreshStatus, onError }: Props) {
  const [found, setFound] = useState<DetectedProvider[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [testing, setTesting] = useState(false);
  const [test, setTest] = useState<AiTest | null>(null);
  const [apiKey, setApiKey] = useState("");

  const scan = useCallback(async () => {
    setScanning(true);
    try {
      setFound(await api.detectAi());
    } catch (e) {
      onError(errText(e));
    } finally {
      setScanning(false);
    }
  }, [onError]);

  useEffect(() => {
    scan();
  }, [scan]);

  const model = s.ai_models[s.ai_provider] ?? "";
  const setModel = (m: string, save = true) => {
    const next = { ...s, ai_models: { ...s.ai_models, [s.ai_provider]: m } };
    setS(next);
    if (save) update({ ai_models: next.ai_models });
  };

  const choose = (p: DetectedProvider) => {
    setTest(null);
    const patch: Partial<Settings> = { ai_provider: p.id, ai_enabled: true };
    // Remember which local server answered, and default to its first model.
    if (p.id === "openai_compat" && p.base_url) patch.openai_url = p.base_url;
    if ((p.id === "ollama" || p.id === "openai_compat") && p.models.length && !s.ai_models[p.id]) {
      patch.ai_models = { ...s.ai_models, [p.id]: p.models[0] };
    }
    update(patch);
    setTimeout(refreshStatus, 50);
  };

  const runTest = async () => {
    setTesting(true);
    setTest(null);
    try {
      setTest(await api.testAi());
    } catch (e) {
      setTest({ ok: false, reply: errText(e), millis: 0 });
    } finally {
      setTesting(false);
    }
  };

  const selected = found?.find((p) => p.id === s.ai_provider);

  return (
    <>
      <div className="py-3 text-xs text-stone-600 leading-relaxed">
        Optional. Powers <b>Enhance</b> (merges your notes with the transcript) and <b>Ask</b> (chat with a meeting). Only{" "}
        <b>text</b> is used, never audio. Transcription itself always runs locally with whisper.cpp.
      </div>

      <label className="flex items-center gap-3 py-2.5 cursor-pointer">
        <button
          type="button"
          role="switch"
          aria-checked={s.ai_enabled}
          onClick={() => {
            update({ ai_enabled: !s.ai_enabled });
            setTimeout(refreshStatus, 50);
          }}
          className={`w-9 h-5 rounded-full relative shrink-0 transition-colors ${s.ai_enabled ? "bg-emerald-600" : "bg-stone-300"}`}
        >
          <span className={`absolute top-0.5 w-4 h-4 rounded-full bg-white shadow transition-all ${s.ai_enabled ? "left-[18px]" : "left-0.5"}`} />
        </button>
        <span className="text-[13.5px] font-medium">Enable AI features</span>
      </label>

      <div className={`py-3 space-y-5 ${s.ai_enabled ? "" : "opacity-50 pointer-events-none"}`}>
        <div className="flex items-center">
          <div className="text-[13.5px] font-medium">Provider</div>
          <span className="flex-1" />
          <button onClick={scan} disabled={scanning} className="flex items-center gap-1.5 text-xs text-stone-500 hover:text-stone-800">
            <RefreshCw size={12} className={scanning ? "animate-spin" : ""} /> Rescan
          </button>
        </div>

        {!found ? (
          <div className="text-xs text-stone-400 flex items-center gap-2">
            <Loader2 size={13} className="animate-spin" /> Looking for AI on this computer…
          </div>
        ) : (
          GROUPS.map((g) => (
            <div key={g.kind}>
              <div className="flex items-center gap-1.5 text-[12px] font-semibold text-stone-700">
                {g.icon} {g.title}
              </div>
              <div className="text-[11.5px] text-stone-500 mb-2">{g.note}</div>
              <div className="space-y-1.5">
                {found
                  .filter((p) => p.kind === g.kind)
                  .map((p) => {
                    const active = s.ai_provider === p.id;
                    return (
                      <button
                        key={p.id}
                        onClick={() => choose(p)}
                        className={`w-full text-left rounded-lg border px-3 py-2 flex items-center gap-3 transition-colors ${
                          active ? "border-emerald-500 bg-emerald-50/50" : "border-stone-200 bg-white hover:border-stone-300"
                        }`}
                      >
                        <span className={`w-2 h-2 rounded-full shrink-0 ${p.available ? "bg-emerald-500" : "bg-stone-300"}`} />
                        <span className="flex-1 min-w-0">
                          <span className="block text-[13px] font-medium">{p.name}</span>
                          <span className="block text-[11.5px] text-stone-500 truncate">{p.detail}</span>
                        </span>
                        {active && <Check size={15} className="text-emerald-600 shrink-0" />}
                      </button>
                    );
                  })}
              </div>
            </div>
          ))
        )}

        {s.ai_provider && (
          <div className="rounded-lg border border-stone-200 bg-white p-3.5 space-y-3">
            <div className="text-[12px] font-semibold text-stone-700">{status.ai_provider_name || selected?.name} settings</div>

            {s.ai_provider === "ollama" && (
              <>
                <div>
                  <div className="text-xs text-stone-600 mb-1">Model</div>
                  {selected?.models.length ? (
                    <select value={model} onChange={(e) => setModel(e.target.value)} className={inputCls}>
                      {!selected.models.includes(model) && <option value={model}>{model || "Choose a model"}</option>}
                      {selected.models.map((m) => (
                        <option key={m} value={m}>
                          {m}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <input value={model} onChange={(e) => setModel(e.target.value, false)} onBlur={() => setModel(model)} placeholder="qwen3:8b" className={inputCls} />
                  )}
                  <div className="text-[11px] text-stone-400 mt-1">
                    Pull models with <code className="font-mono">ollama pull qwen3</code> or <code className="font-mono">ollama pull gemma3</code>, then Rescan.
                  </div>
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div>
                    <div className="text-xs text-stone-600 mb-1">Server URL</div>
                    <input value={s.ollama_url} onChange={(e) => setS({ ...s, ollama_url: e.target.value })} onBlur={() => { update({ ollama_url: s.ollama_url }); scan(); }} className={inputCls} />
                  </div>
                  <div>
                    <div className="text-xs text-stone-600 mb-1">Context window (tokens)</div>
                    <select value={s.ai_context_tokens} onChange={(e) => update({ ai_context_tokens: Number(e.target.value) })} className={inputCls}>
                      {[8192, 16384, 32768, 65536, 131072].map((n) => (
                        <option key={n} value={n}>
                          {n.toLocaleString()}
                          {n === 32768 ? " (≈1 hour meeting)" : ""}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
              </>
            )}

            {s.ai_provider === "openai_compat" && (
              <>
                <div>
                  <div className="text-xs text-stone-600 mb-1">Model</div>
                  {selected?.models.length ? (
                    <select value={model} onChange={(e) => setModel(e.target.value)} className={inputCls}>
                      {!selected.models.includes(model) && <option value={model}>{model || "Choose a model"}</option>}
                      {selected.models.map((m) => (
                        <option key={m} value={m}>
                          {m}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <input value={model} onChange={(e) => setModel(e.target.value, false)} onBlur={() => setModel(model)} placeholder="qwen2.5-7b-instruct" className={inputCls} />
                  )}
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div>
                    <div className="text-xs text-stone-600 mb-1">Server URL (OpenAI-compatible)</div>
                    <input value={s.openai_url} onChange={(e) => setS({ ...s, openai_url: e.target.value })} onBlur={() => { update({ openai_url: s.openai_url }); scan(); }} className={inputCls} />
                  </div>
                  <div>
                    <div className="text-xs text-stone-600 mb-1">API key (only if your server needs one)</div>
                    <input type="password" value={s.openai_key} onChange={(e) => setS({ ...s, openai_key: e.target.value })} onBlur={() => update({ openai_key: s.openai_key })} className={inputCls} />
                  </div>
                </div>
                <div className="text-[11px] text-stone-400">
                  LM Studio: 127.0.0.1:1234/v1 · llama.cpp server: 127.0.0.1:8080/v1 · Jan: 127.0.0.1:1337/v1 · vLLM: 127.0.0.1:8000/v1
                </div>
              </>
            )}

            {(s.ai_provider === "claude_code" || s.ai_provider === "codex" || s.ai_provider === "gemini") && (
              <>
                <div>
                  <div className="text-xs text-stone-600 mb-1">Model (optional)</div>
                  <input value={model} onChange={(e) => setModel(e.target.value, false)} onBlur={() => setModel(model)} placeholder={MODEL_HINTS[s.ai_provider]} className={inputCls} />
                </div>
                <div className="text-[11px] text-stone-500 leading-relaxed">
                  Runs the installed <code className="font-mono">{s.ai_provider === "claude_code" ? "claude" : s.ai_provider}</code> command
                  with its tools turned off, in an empty temporary folder, so it can only read the text you send and reply. If it says
                  you're signed out, open a terminal and run <code className="font-mono">{s.ai_provider === "claude_code" ? "claude" : s.ai_provider === "codex" ? "codex login" : "gemini"}</code> once.
                </div>
              </>
            )}

            {s.ai_provider === "claude_api" && (
              <>
                <div>
                  <div className="text-xs text-stone-600 mb-1">Anthropic API key</div>
                  <div className="flex gap-2">
                    <input
                      type="password"
                      value={apiKey}
                      onChange={(e) => setApiKey(e.target.value)}
                      placeholder={status.has_api_key ? "••••••••••••  (saved in your OS keychain)" : "sk-ant-…"}
                      className={inputCls}
                    />
                    <button
                      disabled={!apiKey.trim()}
                      onClick={() =>
                        api
                          .setApiKey(apiKey)
                          .then(() => {
                            setApiKey("");
                            refreshStatus();
                            scan();
                          })
                          .catch((e) => onError(errText(e)))
                      }
                      className="flex items-center gap-1.5 text-xs bg-stone-900 text-white rounded-md px-3 disabled:opacity-40"
                    >
                      <KeyRound size={13} /> Save
                    </button>
                    {status.has_api_key && (
                      <button onClick={() => api.clearApiKey().then(() => { refreshStatus(); scan(); })} className="text-xs border border-stone-300 rounded-md px-3 hover:bg-stone-50">
                        Remove
                      </button>
                    )}
                  </div>
                </div>
                <div>
                  <div className="text-xs text-stone-600 mb-1">Model</div>
                  <input value={s.claude_model} onChange={(e) => setS({ ...s, claude_model: e.target.value })} onBlur={() => update({ claude_model: s.claude_model.trim() || "claude-sonnet-4-6" })} className={inputCls} />
                </div>
              </>
            )}

            <div className="flex items-center gap-3 pt-1">
              <button
                onClick={runTest}
                disabled={testing}
                className="flex items-center gap-1.5 text-xs border border-stone-300 rounded-md px-3 py-1.5 hover:bg-stone-50 disabled:opacity-40"
              >
                {testing ? <Loader2 size={13} className="animate-spin" /> : <Zap size={13} />} Test connection
              </button>
              {test && (
                <span className={`text-xs flex items-start gap-1.5 ${test.ok ? "text-emerald-700" : "text-red-600"}`}>
                  {test.ok ? <Check size={13} className="mt-px shrink-0" /> : <CircleAlert size={13} className="mt-px shrink-0" />}
                  <span className="break-words">
                    {test.ok ? `${test.reply.slice(0, 140)} · ${(test.millis / 1000).toFixed(1)}s` : test.reply}
                  </span>
                </span>
              )}
            </div>
          </div>
        )}
      </div>
    </>
  );
}
