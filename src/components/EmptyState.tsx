import { Mic, ShieldCheck } from "lucide-react";
import type { Status } from "../lib/api";

export default function EmptyState({ status, onRecord }: { status: Status; onRecord: () => void }) {
  return (
    <div className="h-full grid place-items-center px-8">
      <div className="max-w-md text-center">
        <div className="mx-auto w-12 h-12 rounded-2xl bg-white border border-stone-200 shadow-sm grid place-items-center mb-5">
          <Mic className="text-stone-700" size={22} />
        </div>
        <h1 className="text-xl font-semibold tracking-tight">Ready when your meeting is</h1>
        <p className="text-sm text-stone-500 mt-2 leading-relaxed">
          Start recording from here or from the tray icon. Your microphone is transcribed as <b className="text-me">Me</b> and
          your computer's audio as <b className="text-others">Others</b>. No bot joins the call.
        </p>
        <button
          onClick={onRecord}
          disabled={!!status.recording}
          className="mt-6 inline-flex items-center gap-2 bg-stone-900 text-white text-sm font-medium rounded-lg px-5 py-2.5 hover:bg-stone-800 disabled:opacity-40"
        >
          <Mic size={15} /> Start recording
        </button>
        <p className="mt-6 text-xs text-stone-400 inline-flex items-center gap-1.5">
          <ShieldCheck size={13} /> Audio and transcription stay on this computer.
        </p>
      </div>
    </div>
  );
}
