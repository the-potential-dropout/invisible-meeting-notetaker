import { useCallback, useEffect, useRef, useState } from "react";
import { api, errText, useEvent, type Meeting, type RecorderStatus, type Status } from "./lib/api";
import Sidebar from "./components/Sidebar";
import MeetingView from "./components/MeetingView";
import Onboarding from "./components/Onboarding";
import SettingsDialog from "./components/SettingsDialog";
import EmptyState from "./components/EmptyState";
import SupportPrompt from "./components/SupportPrompt";
import { TermsGate, TERMS_VERSION } from "./components/Legal";
import { X } from "lucide-react";

export default function App() {
  const [status, setStatus] = useState<Status | null>(null);
  const [meetings, setMeetings] = useState<Meeting[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showSupport, setShowSupport] = useState(false);
  const [termsOk, setTermsOk] = useState<boolean | null>(null);
  const supportChecked = useRef(false);

  const refreshStatus = useCallback(() => api.status().then(setStatus).catch((e) => setError(errText(e))), []);
  const refreshMeetings = useCallback(() => api.listMeetings().then(setMeetings).catch((e) => setError(errText(e))), []);

  useEffect(() => {
    refreshStatus();
    refreshMeetings();
    api.getSettings().then((s) => setTermsOk(s.terms_accepted_version >= TERMS_VERSION)).catch(() => setTermsOk(false));
  }, [refreshStatus, refreshMeetings]);

  useEvent<RecorderStatus | null>("recording-state", (rec) => {
    setStatus((s) => (s ? { ...s, recording: rec } : s));
    refreshMeetings();
    refreshStatus();
  });
  useEvent<{ meeting_id: string }>("meeting-updated", () => {
    refreshMeetings();
    refreshStatus();
  });

  // Ask for support gently: once you've finished 3 meetings, not while recording,
  // at most once per app session, and respecting "Maybe later" / "Don't ask again".
  useEffect(() => {
    if (supportChecked.current || !status || status.recording) return;
    const finished = meetings.filter((m) => m.status === "done" && m.duration_ms > 60_000).length;
    if (finished < 3) return;
    supportChecked.current = true;
    api.getSettings().then((s) => {
      if (!s.support_prompt_dismissed && Date.now() > s.support_prompt_snooze_until) setShowSupport(true);
    });
  }, [meetings, status]);
  useEvent<string>("navigate-meeting", (id) => {
    refreshMeetings();
    setSelected(id);
  });
  useEvent<string>("app-error", (msg) => setError(msg));
  useEvent<null>("meeting-auto-stopped", () => setError("The meeting ended, so recording stopped. The transcript is being finalized."));

  const newMeeting = async (record: boolean) => {
    try {
      const m = await api.createMeeting();
      await refreshMeetings();
      setSelected(m.id);
      if (record) {
        await api.startRecording(m.id);
        refreshStatus();
      }
    } catch (e) {
      setError(errText(e));
    }
  };

  if (!status || termsOk === null) return <div className="h-full grid place-items-center text-stone-400 text-sm">Loading…</div>;

  if (!termsOk) return <TermsGate onAccepted={() => setTermsOk(true)} />;

  if (!status.any_model_installed) {
    return <Onboarding status={status} onDone={() => { refreshStatus(); }} />;
  }

  return (
    <div className="h-full flex">
      <Sidebar
        meetings={meetings}
        selected={selected}
        status={status}
        onSelect={setSelected}
        onNew={() => newMeeting(false)}
        onRecordNew={() => newMeeting(true)}
        onSettings={() => setShowSettings(true)}
      />
      <main className="flex-1 min-w-0 flex flex-col">
        {selected ? (
          <MeetingView
            key={selected}
            id={selected}
            status={status}
            onError={setError}
            onChanged={refreshMeetings}
            onDeleted={() => {
              setSelected(null);
              refreshMeetings();
            }}
            onStatusChange={refreshStatus}
          />
        ) : (
          <EmptyState status={status} onRecord={() => newMeeting(true)} />
        )}
      </main>
      {showSettings && (
        <SettingsDialog
          onClose={() => {
            setShowSettings(false);
            refreshStatus();
          }}
        />
      )}
      {showSupport && !showSettings && <SupportPrompt onClose={() => setShowSupport(false)} />}
      {error && (
        <div className="fixed bottom-4 right-4 max-w-md bg-stone-900 text-stone-50 text-sm rounded-lg shadow-lg px-4 py-3 flex gap-3 items-start z-50">
          <span className="flex-1">{error}</span>
          <button onClick={() => setError(null)} className="text-stone-400 hover:text-white" aria-label="Dismiss">
            <X size={16} />
          </button>
        </div>
      )}
    </div>
  );
}
