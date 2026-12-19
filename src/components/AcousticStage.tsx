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
  const amp =
    phase === "recording"
      ? 1 + Math.min(audioLevel * 2.2, 0.9)
      : phase === "refining"
        ? 0.72
        : 1;

  const heading =
    phase === "recording"
      ? `Listening · ${formatDuration(recordSeconds * 1000)}`
      : phase === "refining"
        ? "Polishing…"
        : activeStyleName
          ? `Acoustic Stage · ${activeStyleName}`
          : "Acoustic Stage";

  return (
    <section
      className={phase === "recording" ? "stage-card stage-card--live" : "stage-card"}
      aria-label="Acoustic Stage"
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

      <div
        className="ribbon-wrap"
        aria-hidden="true"
        style={{ transform: `scaleY(${amp.toFixed(2)})` }}
      >
        <svg viewBox="0 0 460 116" preserveAspectRatio="none">
          <defs>
            <linearGradient id="db-wave-main" x1="0" y1="0" x2="1" y2="0">
              <stop offset="0%" stopColor="var(--teal)" stopOpacity="0" />
              <stop offset="28%" stopColor="var(--teal)" stopOpacity="0.92" />
              <stop offset="68%" stopColor="var(--aqua)" stopOpacity="0.88" />
              <stop offset="100%" stopColor="var(--teal-bright)" stopOpacity="0" />
            </linearGradient>
            <linearGradient id="db-wave-soft" x1="0" y1="0" x2="1" y2="0">
              <stop offset="0%" stopColor="var(--aqua)" stopOpacity="0" />
              <stop offset="50%" stopColor="var(--teal-bright)" stopOpacity="0.34" />
              <stop offset="100%" stopColor="var(--teal)" stopOpacity="0" />
            </linearGradient>
          </defs>
          <path
            className="ribbon-c"
            d="M-24 58 C 56 12, 138 104, 224 58 S 362 16, 484 58"
            fill="none"
            stroke="url(#db-wave-soft)"
            strokeWidth="16"
            opacity="0.28"
          />
          <path
            className="ribbon-c"
            d="M-24 58 C 56 12, 138 104, 224 58 S 362 16, 484 58"
            fill="none"
            stroke="url(#db-wave-soft)"
            strokeWidth="2.2"
          />
          <path
            className="ribbon-b"
            d="M-24 58 C 70 96, 150 18, 240 58 S 376 102, 484 58"
            fill="none"
            stroke="url(#db-wave-soft)"
            strokeWidth="2.8"
          />
          <path
            className="ribbon-b"
            d="M-24 58 C 70 84, 150 30, 240 58 S 376 90, 484 58"
            fill="none"
            stroke="url(#db-wave-soft)"
            strokeWidth="1.5"
          />
          <path
            className="ribbon-a"
            d="M-24 58 C 80 12, 166 106, 250 58 S 384 16, 484 58"
            fill="none"
            stroke="url(#db-wave-main)"
            strokeWidth="3.6"
            strokeLinecap="round"
          />
        </svg>
      </div>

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
                ? "Refining…"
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
