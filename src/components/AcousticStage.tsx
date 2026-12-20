import { VoiceWave } from "./VoiceWave";
import { MicIcon, SquareIcon, XIcon } from "./Icons";
import { formatDuration } from "../lib/format";
import type { DictationPhase, LanguageMode } from "../types";

const SHORT_MODES: { id: LanguageMode; label: string }[] = [
  { id: "hinglish_roman", label: "Hinglish" },
  { id: "hinglish_devanagari", label: "ह-En" },
  { id: "english", label: "English" },
  { id: "hindi", label: "हिन्दी" },
];

export function AcousticStage({
  phase,
  audioLevel,
  recordSeconds,
  hotkey,
  languageMode,
  busy,
  activeStyleName,
  onToggleDictation,
  onCancelDictation,
  onSelectLanguage,
}: {
  phase: DictationPhase;
  audioLevel: number;
  recordSeconds: number;
  hotkey: string;
  languageMode: LanguageMode;
  busy: boolean;
  activeStyleName: string | null;
  onToggleDictation: () => void;
  onCancelDictation: () => void;
  onSelectLanguage: (mode: LanguageMode) => void;
}) {
  const heading =
    phase === "recording"
      ? `Listening · ${formatDuration(recordSeconds * 1000)}`
      : phase === "refining"
        ? "Preparing your text…"
        : activeStyleName
          ? `Dictation · ${activeStyleName}`
          : "Dictation";

  return (
    <section
      className={phase === "recording" ? "stage-card stage-card--live" : "stage-card"}
      aria-label="Dictation"
    >
      <div className="stage-head">
        <span className="stage-title">{heading}</span>
        {phase === "recording" || phase === "refining" ? (
          <span
            className={
              phase === "recording"
                ? "pulse-dot pulse-dot--live"
                : "pulse-dot pulse-dot--refine"
            }
            aria-hidden="true"
          />
        ) : (
          <span className="pulse-dot" aria-hidden="true" />
        )}
      </div>

      <VoiceWave level={audioLevel} recording={phase === "recording"} />

      <div className="stage-cta-row">
        <div className="stage-btn-group">
          <button
            type="button"
            className={phase === "recording" ? "btn-stage btn-stage--stop" : "btn-stage"}
            disabled={phase === "refining"}
            onClick={onToggleDictation}
          >
            {phase === "recording" ? <SquareIcon /> : <MicIcon />}
            {phase === "recording"
              ? "Stop & Paste"
              : phase === "refining"
                ? "Please wait…"
                : "Start Dictation"}
          </button>
          {phase === "recording" && (
            <button
              type="button"
              className="btn-ghost-round"
              onClick={onCancelDictation}
              aria-label="Cancel dictation"
            >
              <XIcon />
            </button>
          )}
        </div>
        <kbd className="keycap">{hotkey}</kbd>
      </div>

      <div className="lang-seg" role="group" aria-label="Output language">
        {SHORT_MODES.map((m) => {
          const active = languageMode === m.id;
          return (
            <button
              key={m.id}
              type="button"
              className={active ? "lang-opt lang-opt--on" : "lang-opt"}
              aria-pressed={active}
              disabled={busy}
              onClick={() => onSelectLanguage(m.id)}
            >
              {m.label}
            </button>
          );
        })}
      </div>
    </section>
  );
}
