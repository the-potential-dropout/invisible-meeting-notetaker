import { useEffect, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { Check, Copy, Megaphone, Scale, X } from "lucide-react";
import { api, errText, type Settings } from "../lib/api";
import terms from "../../legal/TERMS.md?raw";
import privacy from "../../legal/PRIVACY.md?raw";
import consent from "../../legal/CONSENT.md?raw";
import notices from "../../legal/THIRD_PARTY_NOTICES.md?raw";
import license from "../../LICENSE?raw";

export const TERMS_VERSION = 1;

export type LegalDoc = "terms" | "privacy" | "consent" | "notices" | "license";

const DOCS: { id: LegalDoc; label: string; body: string; plain?: boolean }[] = [
  { id: "consent", label: "Recording consent", body: consent },
  { id: "terms", label: "Terms of Use", body: terms },
  { id: "privacy", label: "Privacy Policy", body: privacy },
  { id: "license", label: "License", body: license, plain: true },
  { id: "notices", label: "Third-party notices", body: notices },
];

/** Full-screen reader for the bundled legal documents. */
export function LegalViewer({ initial = "terms", onClose }: { initial?: LegalDoc; onClose: () => void }) {
  const [doc, setDoc] = useState<LegalDoc>(initial);
  const current = DOCS.find((d) => d.id === doc)!;
  return (
    <div className="fixed inset-0 bg-black/40 backdrop-blur-[2px] grid place-items-center z-[60] p-6" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="bg-white rounded-xl shadow-2xl w-full max-w-3xl h-[85vh] flex flex-col overflow-hidden border border-stone-200">
        <div className="flex items-center gap-1 px-4 py-2.5 border-b border-stone-200 overflow-x-auto">
          {DOCS.map((d) => (
            <button
              key={d.id}
              onClick={() => setDoc(d.id)}
              className={`whitespace-nowrap text-[12.5px] px-2.5 py-1 rounded-md ${doc === d.id ? "bg-stone-900 text-white" : "text-stone-600 hover:bg-stone-100"}`}
            >
              {d.label}
            </button>
          ))}
          <span className="flex-1" />
          <button onClick={onClose} className="p-1.5 rounded-md hover:bg-stone-100 text-stone-500" aria-label="Close">
            <X size={16} />
          </button>
        </div>
        <div className="flex-1 overflow-y-auto scroll-thin px-7 py-5 select-text">
          {current.plain ? (
            <pre className="whitespace-pre-wrap text-[12.5px] font-mono text-stone-700 leading-relaxed">{current.body}</pre>
          ) : (
            <div className="md">
              <ReactMarkdown
                remarkPlugins={[remarkGfm]}
                components={{
                  // Links between legal docs open inside the viewer.
                  a: ({ href, children }) => {
                    const target = DOCS.find((d) => href?.toUpperCase().includes(d.id === "consent" ? "CONSENT" : d.id === "license" ? "LICENSE" : d.id.toUpperCase()));
                    return target ? (
                      <button className="text-emerald-700 underline" onClick={() => setDoc(target.id)}>
                        {children}
                      </button>
                    ) : (
                      <span className="text-emerald-700">{children}</span>
                    );
                  },
                }}
              >
                {current.body}
              </ReactMarkdown>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

/** Shown before first use (and when the Terms change). Nothing works until accepted. */
export function TermsGate({ onAccepted }: { onAccepted: () => void }) {
  const [agreeTerms, setAgreeTerms] = useState(false);
  const [agreeConsent, setAgreeConsent] = useState(false);
  const [viewer, setViewer] = useState<LegalDoc | null>(null);
  const [error, setError] = useState<string | null>(null);

  const accept = async () => {
    try {
      await api.acceptTerms(TERMS_VERSION);
      onAccepted();
    } catch (e) {
      setError(errText(e));
    }
  };

  const link = (d: LegalDoc, label: string) => (
    <button type="button" className="text-emerald-700 underline underline-offset-2" onClick={() => setViewer(d)}>
      {label}
    </button>
  );

  return (
    <div className="h-full overflow-y-auto scroll-thin">
      <div className="max-w-xl mx-auto px-6 py-10">
        <div className="w-10 h-10 rounded-xl bg-stone-900 grid place-items-center mb-5">
          <Scale size={18} className="text-emerald-400" />
        </div>
        <div className="text-xs font-medium text-stone-500 mb-1">The Potential Dropout Notetaker</div>
        <h1 className="text-2xl font-semibold tracking-tight">Before you start</h1>

        <div className="mt-5 rounded-xl border-2 border-amber-300 bg-amber-50 p-4">
          <div className="flex items-center gap-2 font-semibold text-amber-900 text-[14.5px]">
            <Megaphone size={16} /> You must get consent before recording
          </div>
          <p className="text-[13.5px] text-amber-900/90 mt-1.5 leading-relaxed">
            This app does not add a bot to your call, so <b>other participants are not notified</b>. Before recording or
            transcribing, tell everyone and get their consent. In many places (including several U.S. states and many countries),
            recording without <b>everyone's</b> consent is illegal. If anyone objects, don't record. {link("consent", "Learn more")}
          </p>
        </div>

        <ul className="mt-5 space-y-2.5 text-[13.5px] text-stone-700 leading-relaxed">
          <li>
            <b>Private by design.</b> Audio and transcripts stay on your computer. You are responsible for the recordings you make
            and for deleting them when asked. {link("privacy", "Privacy Policy")}
          </li>
          <li>
            <b>Transcripts and AI summaries can be wrong.</b> Check the original before relying on them for anything important.
          </li>
          <li>
            <b>Optional AI providers</b> you connect receive the text of your notes and transcripts under their own terms.
          </li>
          <li>
            <b>Provided as is, without warranty</b>, and free for noncommercial use only. Commercial use needs a license
            (thepotentialdropout@gmail.com). {link("terms", "Terms of Use")} · {link("license", "License")}
          </li>
        </ul>

        <div className="mt-6 space-y-3">
          <label className="flex items-start gap-3 cursor-pointer">
            <input type="checkbox" checked={agreeConsent} onChange={(e) => setAgreeConsent(e.target.checked)} className="mt-1 w-4 h-4 accent-emerald-600" />
            <span className="text-[13.5px] text-stone-800">
              <b>I will tell everyone and get their consent</b> before recording or transcribing a meeting, and I will follow the
              recording and privacy laws that apply.
            </span>
          </label>
          <label className="flex items-start gap-3 cursor-pointer">
            <input type="checkbox" checked={agreeTerms} onChange={(e) => setAgreeTerms(e.target.checked)} className="mt-1 w-4 h-4 accent-emerald-600" />
            <span className="text-[13.5px] text-stone-800">
              I have read and agree to the {link("terms", "Terms of Use")} and {link("privacy", "Privacy Policy")}.
            </span>
          </label>
        </div>

        <div className="mt-6 flex items-center gap-3">
          <button
            onClick={accept}
            disabled={!agreeTerms || !agreeConsent}
            className="bg-stone-900 text-white text-sm font-medium rounded-lg px-5 py-2.5 hover:bg-stone-800 disabled:opacity-40"
          >
            Agree and continue
          </button>
          <button onClick={() => api.quitApp()} className="text-sm text-stone-500 hover:text-stone-800 px-3 py-2.5">
            Quit
          </button>
        </div>
        {error && <p className="text-sm text-red-600 mt-3">{error}</p>}
        <p className="mt-6 text-[11.5px] text-stone-400">This is not legal advice. If you're unsure whether you may record, ask a lawyer first.</p>
      </div>
      {viewer && <LegalViewer initial={viewer} onClose={() => setViewer(null)} />}
    </div>
  );
}

/** Consent reminder shown while recording, with a one-click consent message for the meeting chat. */
export function ConsentBanner({ compact }: { compact?: boolean }) {
  const [msg, setMsg] = useState("");
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    api.getSettings().then((s: Settings) => setMsg(s.consent_message)).catch(() => {});
  }, []);
  const copy = async () => {
    await navigator.clipboard.writeText(msg);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };
  if (compact) {
    return (
      <button onClick={copy} className="p-1.5 rounded-md hover:bg-white/10 text-amber-300" title="Copy a consent message to paste into the meeting chat">
        {copied ? <Check size={14} /> : <Megaphone size={14} />}
      </button>
    );
  }
  return (
    <div className="mt-2.5 flex items-center gap-2 text-[12.5px] bg-amber-50 border border-amber-200 text-amber-900 rounded-lg px-3 py-1.5">
      <Megaphone size={14} className="shrink-0" />
      <span className="flex-1">Make sure everyone in this meeting knows it's being recorded and has agreed.</span>
      <button onClick={copy} className="flex items-center gap-1 font-medium hover:underline whitespace-nowrap">
        {copied ? <Check size={13} /> : <Copy size={13} />} {copied ? "Copied" : "Copy consent message"}
      </button>
    </div>
  );
}
