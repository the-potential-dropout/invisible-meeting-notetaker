import { Heart, X } from "lucide-react";
import { api } from "../lib/api";

/** A friendly, occasional ask to support the project on Patreon. */
export default function SupportPrompt({ onClose }: { onClose: () => void }) {
  const answer = (never: boolean) => {
    api.supportPromptAnswer(never).catch(() => {});
    onClose();
  };
  return (
    <div className="fixed inset-0 bg-black/30 backdrop-blur-[2px] grid place-items-center z-40 p-6">
      <div className="bg-white rounded-2xl shadow-2xl w-full max-w-md border border-stone-200 overflow-hidden">
        <div className="bg-gradient-to-br from-rose-50 to-amber-50 px-6 pt-6 pb-5 relative">
          <button onClick={() => answer(false)} className="absolute right-3 top-3 p-1.5 rounded-md hover:bg-white/60 text-stone-500" aria-label="Close">
            <X size={16} />
          </button>
          <div className="w-11 h-11 rounded-xl bg-rose-500 grid place-items-center shadow-sm">
            <Heart size={20} className="text-white" fill="currentColor" />
          </div>
          <h2 className="text-lg font-semibold tracking-tight mt-4">Enjoying the notetaker?</h2>
          <p className="text-[13.5px] text-stone-600 mt-1.5 leading-relaxed">
            The Potential Dropout Notetaker is free, private and independently made. If it saves you time in your meetings, please consider
            supporting it on Patreon. It keeps the app free and funds new features.
          </p>
        </div>
        <div className="px-6 py-4 space-y-2">
          <button
            onClick={() => {
              api.openSupport().catch(() => {});
              answer(false);
            }}
            className="w-full flex items-center justify-center gap-2 text-[14px] font-semibold bg-rose-600 hover:bg-rose-500 text-white rounded-lg py-2.5"
          >
            <Heart size={15} fill="currentColor" /> Support on Patreon
          </button>
          <div className="flex gap-2">
            <button onClick={() => answer(false)} className="flex-1 text-[12.5px] text-stone-600 hover:bg-stone-100 rounded-md py-2">
              Maybe later
            </button>
            <button onClick={() => answer(true)} className="flex-1 text-[12.5px] text-stone-400 hover:bg-stone-100 rounded-md py-2">
              Don't ask again
            </button>
          </div>
          <p className="text-[11px] text-stone-400 text-center">Opens patreon.com/cw/ThePotentialDropout in your browser.</p>
        </div>
      </div>
    </div>
  );
}
