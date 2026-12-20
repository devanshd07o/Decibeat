import { VoiceWave } from "./VoiceWave";
import { MicIcon, SquareIcon, XIcon } from "./Icons";
import { formatDuration } from "../lib/format";
import type { DictationPhase, LanguageMode, VoiceMode } from "../types";

const SHORT_MODES: { id: LanguageMode; label: string }[] = [
  { id: "hinglish_roman", label: "Hinglish" },
  { id: "hinglish_devanagari", label: "ह-En" },
  { id: "english", label: "English" },
  { id: "hindi", label: "हिन्दी" },
];

export function AcousticStage({
  phase,
  mode,
  actionModeReady,
  computerUseReady,
  audioLevel,
  recordSeconds,
  hotkey,
  languageMode,
  busy,
  activeStyleName,
  onToggleDictation,
  onCancelDictation,
  onSelectLanguage,
  onSelectMode,
}: {
  phase: DictationPhase;
  mode: VoiceMode;
  actionModeReady: boolean;
  computerUseReady: boolean;
  audioLevel: number;
  recordSeconds: number;
  hotkey: string;
  languageMode: LanguageMode;
  busy: boolean;
  activeStyleName: string | null;
  onToggleDictation: () => void;
  onCancelDictation: () => void;
  onSelectLanguage: (mode: LanguageMode) => void;
  onSelectMode: (mode: VoiceMode) => void;
}) {
  const modeOptions: { id: VoiceMode; label: string }[] = [
    { id: "dictate", label: "Dictate" },
    ...(actionModeReady ? [{ id: "action" as const, label: "Action" }] : []),
    ...(computerUseReady ? [{ id: "computer_use" as const, label: "Control" }] : []),
  ];
  const isAction = actionModeReady && mode === "action";
  const isControl = computerUseReady && mode === "computer_use";
  const baseTitle = isControl ? "Computer Control" : isAction ? "AI Action" : "Dictation";
  const heading =
    phase === "recording"
      ? `Listening · ${formatDuration(recordSeconds * 1000)}`
      : phase === "refining"
        ? isControl
          ? "Planning actions…"
          : isAction
            ? "Generating result…"
            : "Preparing your text…"
        : activeStyleName && !isAction && !isControl
          ? `${baseTitle} · ${activeStyleName}`
          : baseTitle;

  return (
    <section
      className={phase === "recording" ? "stage-card stage-card--live" : "stage-card"}
      aria-label={baseTitle}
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

      {modeOptions.length > 1 && (
        <div
          className={modeOptions.length >= 3 ? "lang-seg mode-seg mode-seg--3" : "lang-seg mode-seg"}
          role="group"
          aria-label="Voice mode"
        >
          {modeOptions.map((m) => {
            const active = mode === m.id;
            return (
              <button
                key={m.id}
                type="button"
                className={active ? "lang-opt lang-opt--on" : "lang-opt"}
                aria-pressed={active}
                disabled={busy || phase === "recording" || phase === "refining"}
                onClick={() => onSelectMode(m.id)}
              >
                {m.label}
              </button>
            );
          })}
        </div>
      )}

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
              ? isControl
                ? "Run Steps"
                : "Stop & Paste"
              : phase === "refining"
                ? "Please wait…"
                : isControl
                  ? "Speak Command"
                  : isAction
                    ? "Run Action"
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
