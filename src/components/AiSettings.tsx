import { useCallback, useEffect, useRef, useState } from "react";
import {
  Check, ChevronDown, CircleAlert, Cloud, Download, ExternalLink, HardDrive, KeyRound, Loader2, Monitor, Play,
  RefreshCw, Terminal, Zap,
} from "lucide-react";
import { api, errText, useEvent, type AiTest, type DetectedProvider, type Settings, type Status } from "../lib/api";

interface Props {
  s: Settings;
  setS: (s: Settings) => void;
  update: (patch: Partial<Settings>) => void;
  status: Status;
  refreshStatus: () => void;
  onError: (msg: string) => void;
}

interface PullProgress {
  model: string;
  status: string;
  completed: number;
  total: number;
  done: boolean;
  error: string | null;
}

const inputCls = "w-full text-[13px] bg-white border border-stone-300 rounded-md px-2.5 py-1.5 outline-none focus:border-stone-500";
const btnPrimary = "inline-flex items-center gap-1.5 text-xs font-medium bg-stone-900 text-white rounded-md px-3 py-1.5 hover:bg-stone-800 disabled:opacity-40";
const btnSecondary = "inline-flex items-center gap-1.5 text-xs border border-stone-300 bg-white rounded-md px-3 py-1.5 hover:bg-stone-50 disabled:opacity-40";

const BLURB: Record<string, string> = {
  ollama: "Run Qwen, Gemma, Llama, Mistral or DeepSeek on this computer. Free and fully private.",
  openai_compat: "Use a model loaded in LM Studio, llama.cpp, Jan or vLLM. Fully private.",
  codex: "Use GPT through your ChatGPT plan via the Codex app. No API key.",
  claude_code: "Use Claude through your Claude plan via the Claude Code app. No API key.",
  gemini: "Use Gemini through your Google account via the Gemini CLI. No API key.",
  openai_api: "Use GPT models with an OpenAI API key (pay as you go).",
  claude_api: "Use Claude models with an Anthropic API key (pay as you go).",
};

const ORDER = ["ollama", "openai_compat", "codex", "claude_code", "gemini", "openai_api", "claude_api"];

const GROUPS: { kind: DetectedProvider["kind"]; title: string; icon: React.ReactNode; note: string }[] = [
  { kind: "local", title: "Private: runs on this computer", icon: <HardDrive size={14} />, note: "Nothing leaves your machine." },
  { kind: "cli", title: "Use an AI subscription you already have", icon: <Monitor size={14} />, note: "Signs in with your existing plan. Text goes to that provider." },
  { kind: "cloud", title: "Use an API key", icon: <Cloud size={14} />, note: "Billed by the provider per use." },
];

const OLLAMA_PICKS = [
  { id: "qwen3:8b", label: "Qwen 3 · 8B", note: "≈5 GB · best quality" },
  { id: "gemma3:4b", label: "Gemma 3 · 4B", note: "≈3 GB · fast" },
  { id: "llama3.2:3b", label: "Llama 3.2 · 3B", note: "≈2 GB · lightest" },
];

const CLAUDE_CODE_MODELS = [
  { id: "", label: "Default" },
  { id: "sonnet", label: "Sonnet" },
  { id: "opus", label: "Opus" },
  { id: "haiku", label: "Haiku" },
];

type Readiness = { label: string; tone: "ok" | "warn" | "off" };

function readiness(p: DetectedProvider, s: Settings, status: Status): Readiness {
  switch (p.id) {
    case "ollama":
      if (p.available) return { label: "Ready", tone: "ok" };
      if (p.models.length === 0 && p.detail.startsWith("Running")) return { label: "Needs a model", tone: "warn" };
      return p.installed ? { label: "Not running", tone: "warn" } : { label: "Not installed", tone: "off" };
    case "openai_compat":
      return p.available ? { label: "Ready", tone: "ok" } : { label: "Not running", tone: "off" };
    case "claude_code":
    case "codex":
      if (!p.installed) return { label: "Not installed", tone: "off" };
      if (p.signed_in === false) return { label: "Needs sign-in", tone: "warn" };
      return { label: "Ready", tone: "ok" };
    case "gemini":
      return p.installed ? { label: "Installed", tone: "ok" } : { label: "Not installed", tone: "off" };
    case "claude_api":
      return status.has_api_key ? { label: "Key saved", tone: "ok" } : { label: "Needs key", tone: "off" };
    case "openai_api":
      return p.available ? { label: "Ready", tone: "ok" } : p.detail.startsWith("API key saved") ? { label: "Key rejected", tone: "warn" } : { label: "Needs key", tone: "off" };
    default:
      return { label: s.ai_provider === p.id ? "Selected" : "", tone: "off" };
  }
}

function Pill({ r }: { r: Readiness }) {
  const cls =
    r.tone === "ok" ? "bg-emerald-50 text-emerald-700" : r.tone === "warn" ? "bg-amber-50 text-amber-700" : "bg-stone-100 text-stone-500";
  return <span className={`text-[10.5px] font-medium rounded-full px-2 py-0.5 ${cls}`}>{r.label}</span>;
}

function Step({ n, done, title, children }: { n: number; done: boolean; title: string; children?: React.ReactNode }) {
  return (
    <div className="flex gap-3">
      <div
        className={`w-5 h-5 rounded-full grid place-items-center text-[10.5px] font-semibold shrink-0 mt-0.5 ${
          done ? "bg-emerald-600 text-white" : "bg-stone-200 text-stone-600"
        }`}
      >
        {done ? <Check size={11} strokeWidth={3} /> : n}
      </div>
      <div className="flex-1 min-w-0 pb-1">
        <div className={`text-[12.5px] font-medium ${done ? "text-stone-500" : "text-stone-800"}`}>{title}</div>
        {children && <div className="mt-1.5 space-y-2">{children}</div>}
      </div>
    </div>
  );
}

function TestResult({ t }: { t: AiTest }) {
  return (
    <div className={`text-xs rounded-md px-2.5 py-2 flex items-start gap-1.5 ${t.ok ? "bg-emerald-50 text-emerald-800" : "bg-red-50 text-red-700"}`}>
      {t.ok ? <Check size={13} className="mt-px shrink-0" /> : <CircleAlert size={13} className="mt-px shrink-0" />}
      <span className="break-words">
        {t.ok ? (
          <>
            <b>Connected.</b> “{t.reply.slice(0, 160)}” · {(t.millis / 1000).toFixed(1)}s
          </>
        ) : (
          t.reply
        )}
      </span>
    </div>
  );
}

export default function AiSettings({ s, setS, update, status, refreshStatus, onError }: Props) {
  const [found, setFound] = useState<DetectedProvider[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [tests, setTests] = useState<Record<string, AiTest | "running">>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [keyInput, setKeyInput] = useState("");
  const [customModel, setCustomModel] = useState("");
  const [pull, setPull] = useState<PullProgress | null>(null);
  const [waitingFor, setWaitingFor] = useState<string | null>(null);
  const waitUntil = useRef(0);

  const scan = useCallback(async () => {
    setScanning(true);
    try {
      const f = await api.detectAi();
      setFound(f);
      return f;
    } catch (e) {
      onError(errText(e));
      return null;
    } finally {
      setScanning(false);
    }
  }, [onError]);

  useEffect(() => {
    scan().then((f) => {
      if (!f) return;
      setOpen((cur) => cur ?? (s.ai_provider || f.find((p) => readiness(p, s, status).tone === "ok")?.id || "ollama"));
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // After opening a sign-in window or starting a server, keep checking until it's done.
  useEffect(() => {
    if (!waitingFor) return;
    const t = setInterval(async () => {
      const f = await scan();
      const p = f?.find((x) => x.id === waitingFor);
      const ready = p && readiness(p, s, status).tone === "ok";
      if (ready || Date.now() > waitUntil.current) setWaitingFor(null);
    }, 4000);
    return () => clearInterval(t);
  }, [waitingFor, scan, s, status]);

  useEvent<PullProgress>("ollama-pull-progress", (p) => {
    setPull(p.done ? null : p);
    if (p.done) {
      if (p.error) onError(p.error);
      else {
        const next = { ...s.ai_models, ollama: p.model };
        setS({ ...s, ai_models: next });
        update({ ai_models: next });
      }
      scan();
    }
  });

  const waitFor = (id: string) => {
    waitUntil.current = Date.now() + 180_000;
    setWaitingFor(id);
  };

  const modelOf = (id: string) => s.ai_models[id] ?? "";
  const setModel = (id: string, m: string, save = true) => {
    const next = { ...s, ai_models: { ...s.ai_models, [id]: m } };
    setS(next);
    if (save) update({ ai_models: next.ai_models });
  };

  const act = async (label: string, fn: () => Promise<unknown>) => {
    setBusy(label);
    try {
      await fn();
    } catch (e) {
      onError(errText(e));
    } finally {
      setBusy(null);
    }
  };

  /** Run the connection test; on success make this the active provider. */
  const testAndUse = async (p: DetectedProvider, activate = true) => {
    setTests((t) => ({ ...t, [p.id]: "running" }));
    const patch: Partial<Settings> = {};
    if (p.id === "openai_compat" && p.base_url && p.base_url !== s.openai_url) patch.openai_url = p.base_url;
    if (Object.keys(patch).length) update(patch);
    let result: AiTest;
    try {
      result = await api.testAi(p.id, modelOf(p.id));
    } catch (e) {
      result = { ok: false, reply: errText(e), millis: 0 };
    }
    setTests((t) => ({ ...t, [p.id]: result }));
    if (result.ok && activate) {
      update({ ...patch, ai_provider: p.id, ai_enabled: true });
      setTimeout(refreshStatus, 50);
    }
  };

  const testAllReady = async () => {
    if (!found) return;
    for (const p of found.filter((x) => readiness(x, s, status).tone === "ok")) {
      await testAndUse(p, false);
    }
  };

  const sorted = found ? [...found].sort((a, b) => ORDER.indexOf(a.id) - ORDER.indexOf(b.id)) : [];
  const active = found?.find((p) => p.id === s.ai_provider);

  const testBlock = (p: DetectedProvider, n: number, title = "Test the connection and use it") => {
    const t = tests[p.id];
    const isActive = s.ai_provider === p.id && s.ai_enabled;
    return (
      <Step n={n} done={!!t && t !== "running" && t.ok} title={title}>
        <div className="flex flex-wrap items-center gap-2">
          <button className={btnPrimary} onClick={() => testAndUse(p)} disabled={t === "running"}>
            {t === "running" ? <Loader2 size={13} className="animate-spin" /> : <Zap size={13} />}
            {t === "running" ? "Testing…" : isActive ? "Test again" : `Test & use ${p.name}`}
          </button>
          {isActive && (
            <span className="text-xs text-emerald-700 font-medium inline-flex items-center gap-1">
              <Check size={13} /> In use for Enhance & Ask
            </span>
          )}
        </div>
        {t && t !== "running" && <TestResult t={t} />}
      </Step>
    );
  };

  const renderSetup = (p: DetectedProvider) => {
    switch (p.id) {
      case "ollama": {
        const running = p.detail.startsWith("Running");
        return (
          <>
            <Step n={1} done={p.installed || running} title="Install Ollama">
              {!(p.installed || running) && (
                <div className="flex gap-2">
                  <button className={btnPrimary} onClick={() => act("install", () => api.aiOpenInstall("ollama"))}>
                    <Download size={13} /> Download Ollama
                  </button>
                  <button className={btnSecondary} onClick={() => { waitFor("ollama"); scan(); }}>
                    <RefreshCw size={13} /> I've installed it
                  </button>
                </div>
              )}
            </Step>
            <Step n={2} done={running} title="Start Ollama">
              {(p.installed || running) && !running && (
                <button className={btnPrimary} disabled={busy === "start"} onClick={() => act("start", async () => { await api.aiStartOllama(); await scan(); })}>
                  {busy === "start" ? <Loader2 size={13} className="animate-spin" /> : <Play size={13} />} Start Ollama
                </button>
              )}
            </Step>
            <Step n={3} done={p.models.length > 0 && !!modelOf("ollama")} title="Choose an open-source model">
              {running && (
                <>
                  {p.models.length > 0 && (
                    <select value={modelOf("ollama")} onChange={(e) => setModel("ollama", e.target.value)} className={inputCls}>
                      {!p.models.includes(modelOf("ollama")) && <option value={modelOf("ollama")}>{modelOf("ollama") || "Choose a downloaded model"}</option>}
                      {p.models.map((m) => (
                        <option key={m} value={m}>
                          {m}
                        </option>
                      ))}
                    </select>
                  )}
                  <div className="text-[11.5px] text-stone-500">{p.models.length ? "Or download another:" : "Download one (one click):"}</div>
                  <div className="flex flex-wrap gap-2">
                    {OLLAMA_PICKS.filter((m) => !p.models.includes(m.id)).map((m) => (
                      <button
                        key={m.id}
                        disabled={!!pull}
                        onClick={() => act("pull", () => api.aiOllamaPull(m.id))}
                        className="text-left border border-stone-300 bg-white rounded-md px-2.5 py-1.5 hover:border-stone-500 disabled:opacity-40"
                      >
                        <span className="block text-xs font-medium">{m.label}</span>
                        <span className="block text-[10.5px] text-stone-500">{m.note}</span>
                      </button>
                    ))}
                  </div>
                  <div className="flex gap-2">
                    <input value={customModel} onChange={(e) => setCustomModel(e.target.value)} placeholder="Any model from ollama.com/library, e.g. mistral" className={inputCls} />
                    <button className={btnSecondary} disabled={!customModel.trim() || !!pull} onClick={() => act("pull", () => api.aiOllamaPull(customModel.trim()))}>
                      <Download size={13} /> Get
                    </button>
                  </div>
                  {pull && (
                    <div>
                      <div className="h-1.5 bg-stone-200 rounded-full overflow-hidden">
                        <div className="h-full bg-emerald-500 transition-all" style={{ width: `${pull.total ? Math.max(2, (pull.completed / pull.total) * 100) : 2}%` }} />
                      </div>
                      <div className="text-[11px] text-stone-500 mt-1 flex justify-between">
                        <span>
                          Downloading {pull.model} · {pull.status}
                        </span>
                        {pull.total > 0 && <span>{((pull.completed / pull.total) * 100).toFixed(0)}%</span>}
                      </div>
                    </div>
                  )}
                </>
              )}
            </Step>
            {testBlock(p, 4)}
          </>
        );
      }

      case "openai_compat":
        return (
          <>
            <Step n={1} done={p.available} title="Install LM Studio (or llama.cpp, Jan, vLLM)">
              {!p.available && (
                <button className={btnSecondary} onClick={() => act("install", () => api.aiOpenInstall("openai_compat"))}>
                  <ExternalLink size={13} /> Get LM Studio
                </button>
              )}
            </Step>
            <Step n={2} done={p.available} title="Load a model and start the local server">
              {!p.available && (
                <>
                  <div className="text-[11.5px] text-stone-600 leading-relaxed">
                    In LM Studio: download a model (e.g. <b>Qwen</b> or <b>Gemma</b>), open the <b>Developer</b> tab and switch the server
                    <b> on</b>. The notetaker finds it automatically.
                  </div>
                  <button className={btnSecondary} onClick={() => { waitFor("openai_compat"); scan(); }}>
                    {waitingFor === "openai_compat" ? <Loader2 size={13} className="animate-spin" /> : <RefreshCw size={13} />}
                    {waitingFor === "openai_compat" ? "Watching for the server…" : "Check again"}
                  </button>
                </>
              )}
              {p.available && <div className="text-[11.5px] text-stone-500">{p.detail}</div>}
            </Step>
            <Step n={3} done={!!modelOf("openai_compat")} title="Choose the model">
              {p.models.length > 0 ? (
                <select value={modelOf("openai_compat")} onChange={(e) => setModel("openai_compat", e.target.value)} className={inputCls}>
                  {!p.models.includes(modelOf("openai_compat")) && <option value={modelOf("openai_compat")}>{modelOf("openai_compat") || "Choose a model"}</option>}
                  {p.models.map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              ) : null}
              <details className="text-[11.5px] text-stone-500">
                <summary className="cursor-pointer">Custom server address</summary>
                <div className="mt-2 grid grid-cols-2 gap-2">
                  <input value={s.openai_url} onChange={(e) => setS({ ...s, openai_url: e.target.value })} onBlur={() => { update({ openai_url: s.openai_url }); scan(); }} className={inputCls} />
                  <input type="password" placeholder="API key (if required)" value={s.openai_key} onChange={(e) => setS({ ...s, openai_key: e.target.value })} onBlur={() => update({ openai_key: s.openai_key })} className={inputCls} />
                </div>
              </details>
            </Step>
            {testBlock(p, 4)}
          </>
        );

      case "codex":
      case "claude_code":
      case "gemini": {
        const login = p.id === "codex" ? "codex_login" : p.id === "claude_code" ? "claude_login" : "gemini_login";
        const npmInstall = p.id === "codex" ? "install_codex" : p.id === "gemini" ? "install_gemini" : null;
        const signedKnown = p.signed_in !== null;
        const signedIn = p.signed_in === true;
        const account = p.id === "codex" ? "ChatGPT" : p.id === "claude_code" ? "Claude" : "Google";
        return (
          <>
            <Step n={1} done={p.installed} title={`Install ${p.name}`}>
              {!p.installed && (
                <div className="flex flex-wrap gap-2">
                  {npmInstall && (
                    <button className={btnPrimary} onClick={() => act("install", async () => { await api.aiOpenTerminal(npmInstall); waitFor(p.id); })}>
                      <Terminal size={13} /> Install in one click
                    </button>
                  )}
                  <button className={npmInstall ? btnSecondary : btnPrimary} onClick={() => act("install", () => api.aiOpenInstall(p.id))}>
                    <ExternalLink size={13} /> Install guide
                  </button>
                  <button className={btnSecondary} onClick={() => { waitFor(p.id); scan(); }}>
                    <RefreshCw size={13} /> I've installed it
                  </button>
                </div>
              )}
              {npmInstall && !p.installed && <div className="text-[11px] text-stone-400">One-click install needs Node.js (nodejs.org).</div>}
            </Step>
            <Step n={2} done={signedIn} title={`Sign in with your ${account} account`}>
              {p.installed && !signedIn && (
                <>
                  <div className="flex flex-wrap gap-2">
                    <button className={btnPrimary} onClick={() => act("login", async () => { await api.aiOpenTerminal(login); waitFor(p.id); })}>
                      <Terminal size={13} /> Open sign-in
                    </button>
                    <button className={btnSecondary} onClick={() => scan()}>
                      <RefreshCw size={13} className={scanning ? "animate-spin" : ""} /> Check again
                    </button>
                  </div>
                  <div className="text-[11.5px] text-stone-500 leading-relaxed">
                    A terminal window opens; follow the browser sign-in, then come back.{" "}
                    {waitingFor === p.id && <span className="text-stone-700">Waiting for you to finish signing in…</span>}
                    {!signedKnown && " Gemini doesn't report sign-in status, so the test below confirms it."}
                  </div>
                </>
              )}
            </Step>
            <Step n={3} done={true} title="Model (optional)">
              {p.id === "claude_code" ? (
                <div className="flex flex-wrap gap-1.5">
                  {CLAUDE_CODE_MODELS.map((m) => (
                    <button
                      key={m.id}
                      onClick={() => setModel(p.id, m.id)}
                      className={`text-xs rounded-full px-3 py-1 border ${modelOf(p.id) === m.id ? "bg-stone-900 text-white border-stone-900" : "bg-white border-stone-300 hover:border-stone-500"}`}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              ) : (
                <>
                  <input
                    value={modelOf(p.id)}
                    onChange={(e) => setModel(p.id, e.target.value, false)}
                    onBlur={() => setModel(p.id, modelOf(p.id))}
                    placeholder={p.id === "codex" ? "Leave empty to use Codex's default" : "Leave empty for the default"}
                    className={inputCls}
                  />
                  {p.id === "codex" && (
                    <div className="text-[11px] text-stone-400">If the test says a model isn't available on your plan, enter one your ChatGPT plan includes.</div>
                  )}
                </>
              )}
            </Step>
            {testBlock(p, 4)}
          </>
        );
      }

      case "claude_api":
      case "openai_api": {
        const isOpenAI = p.id === "openai_api";
        const hasKey = isOpenAI ? !p.detail.startsWith("Needs") : status.has_api_key;
        return (
          <>
            <Step n={1} done={hasKey} title={`Get an API key from ${isOpenAI ? "OpenAI" : "Anthropic"}`}>
              {!hasKey && (
                <button className={btnSecondary} onClick={() => act("key", () => api.aiOpenInstall(p.id))}>
                  <ExternalLink size={13} /> Open {isOpenAI ? "platform.openai.com" : "the Anthropic Console"}
                </button>
              )}
            </Step>
            <Step n={2} done={hasKey} title="Paste it here (saved in your OS keychain)">
              <div className="flex gap-2">
                <input
                  type="password"
                  value={keyInput}
                  onChange={(e) => setKeyInput(e.target.value)}
                  placeholder={hasKey ? "•••••••••••• saved" : isOpenAI ? "sk-…" : "sk-ant-…"}
                  className={inputCls}
                />
                <button
                  className={btnPrimary}
                  disabled={!keyInput.trim()}
                  onClick={() =>
                    act("key", async () => {
                      await api.setSecret(isOpenAI ? "openai" : "anthropic", keyInput);
                      setKeyInput("");
                      refreshStatus();
                      await scan();
                    })
                  }
                >
                  <KeyRound size={13} /> Save
                </button>
                {hasKey && (
                  <button className={btnSecondary} onClick={() => act("key", async () => { await api.clearSecret(isOpenAI ? "openai" : "anthropic"); refreshStatus(); await scan(); })}>
                    Remove
                  </button>
                )}
              </div>
            </Step>
            <Step n={3} done={isOpenAI ? !!modelOf("openai_api") : true} title="Choose the model">
              {isOpenAI ? (
                p.models.length ? (
                  <select value={modelOf("openai_api")} onChange={(e) => setModel("openai_api", e.target.value)} className={inputCls}>
                    {!p.models.includes(modelOf("openai_api")) && <option value={modelOf("openai_api")}>{modelOf("openai_api") || "Choose a GPT model"}</option>}
                    {p.models.map((m) => (
                      <option key={m} value={m}>
                        {m}
                      </option>
                    ))}
                  </select>
                ) : (
                  <div className="text-[11.5px] text-stone-500">Models appear here once your key is saved.</div>
                )
              ) : (
                <input value={s.claude_model} onChange={(e) => setS({ ...s, claude_model: e.target.value })} onBlur={() => update({ claude_model: s.claude_model.trim() || "claude-sonnet-4-6" })} className={inputCls} />
              )}
            </Step>
            {testBlock(p, 4)}
          </>
        );
      }
    }
    return null;
  };

  return (
    <>
      <div className="py-3 text-xs text-stone-600 leading-relaxed">
        Optional. Powers <b>Enhance</b> (turns your notes + transcript into clean notes) and <b>Ask</b> (chat with a meeting). Only{" "}
        <b>text</b> is used, never audio. Transcription itself always stays on this computer.
      </div>

      <div className="flex items-center gap-3 py-2.5">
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
        <span className="text-[13.5px] font-medium flex-1">AI features {s.ai_enabled ? "on" : "off"}</span>
        {active && s.ai_enabled && (
          <span className="text-xs text-stone-500">
            Using <b className="text-stone-800">{active.name}</b>
            {modelOf(active.id) ? ` · ${modelOf(active.id)}` : ""}
          </span>
        )}
      </div>

      <div className="py-3 space-y-5">
        <div className="flex items-center gap-2">
          <div className="text-[13.5px] font-medium flex-1">Connect an AI</div>
          <button onClick={testAllReady} disabled={!found} className={btnSecondary} title="Run a connection test on every provider that looks ready">
            <Zap size={13} /> Test all ready
          </button>
          <button onClick={() => scan()} disabled={scanning} className={btnSecondary}>
            <RefreshCw size={13} className={scanning ? "animate-spin" : ""} /> Rescan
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
              <div className="space-y-2">
                {sorted
                  .filter((p) => p.kind === g.kind)
                  .map((p) => {
                    const r = readiness(p, s, status);
                    const isOpen = open === p.id;
                    const isActive = s.ai_provider === p.id && s.ai_enabled;
                    const t = tests[p.id];
                    return (
                      <div key={p.id} className={`rounded-lg border bg-white ${isActive ? "border-emerald-500" : "border-stone-200"}`}>
                        <button onClick={() => setOpen(isOpen ? null : p.id)} className="w-full text-left px-3.5 py-2.5 flex items-center gap-3">
                          <span className="flex-1 min-w-0">
                            <span className="flex items-center gap-2">
                              <span className="text-[13px] font-semibold">{p.name}</span>
                              <Pill r={r} />
                              {isActive && <span className="text-[10.5px] font-medium rounded-full px-2 py-0.5 bg-stone-900 text-white">In use</span>}
                              {t && t !== "running" && (
                                <span className={`text-[10.5px] inline-flex items-center gap-0.5 ${t.ok ? "text-emerald-700" : "text-red-600"}`}>
                                  {t.ok ? <Check size={11} /> : <CircleAlert size={11} />} {t.ok ? "test passed" : "test failed"}
                                </span>
                              )}
                              {t === "running" && <Loader2 size={12} className="animate-spin text-stone-400" />}
                            </span>
                            <span className="block text-[11.5px] text-stone-500 mt-0.5">{BLURB[p.id]}</span>
                          </span>
                          <ChevronDown size={16} className={`text-stone-400 transition-transform ${isOpen ? "rotate-180" : ""}`} />
                        </button>
                        {isOpen && (
                          <div className="px-3.5 pb-3.5 pt-1 border-t border-stone-100 space-y-3">
                            <div className="text-[11px] text-stone-400 pt-2">{p.detail}</div>
                            {renderSetup(p)}
                          </div>
                        )}
                      </div>
                    );
                  })}
              </div>
            </div>
          ))
        )}
      </div>
    </>
  );
}
