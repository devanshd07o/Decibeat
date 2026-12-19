import { CheckIcon, CopyIcon, UndoIcon } from "./Icons";
import { formatClock } from "../lib/format";
import type { HistoryEntry } from "../types";

function langDotClass(label: string): string {
  if (label === "ह-En" || label === "हिं") return "mdot mdot--sky";
  if (label === "EN") return "mdot mdot--aqua";
  return "mdot mdot--teal";
}

export function TimelineRow({
  entry,
  copied,
  expandedRaw,
  compact = false,
  onCopy,
  onToggleRaw,
  onToggleDismiss,
}: {
  entry: HistoryEntry;
  copied: boolean;
  expandedRaw: boolean;
  compact?: boolean;
  onCopy: (entry: HistoryEntry) => void;
  onToggleRaw: (id: number) => void;
  onToggleDismiss: (entry: HistoryEntry) => void;
}) {
  return (
    <article className={compact ? "note-card note-card--compact" : "note-card"}>
      {entry.dismissed ? (
        <div className="note-dismissed">
          <span>Transcript dismissed.</span>
          <button
            type="button"
            className="btn-link"
            onClick={() => onToggleDismiss(entry)}
          >
            <UndoIcon />
            Recover
          </button>
        </div>
      ) : (
        <>
          <div className="note-main">
            <div className="note-meta">
              <span className={langDotClass(entry.languageLabel)} aria-hidden="true" />
              <span>{formatClock(entry.timestampMs)}</span>
              {entry.targetApp && <span>· {entry.targetApp}</span>}
              {!compact && <span>· {entry.languageLabel}</span>}
              {!compact && entry.latencyMs > 0 && <span>· {entry.latencyMs} ms</span>}
            </div>
            <p className="note-text">{entry.refinedText}</p>
            {expandedRaw && <p className="note-raw">Raw: {entry.rawText}</p>}
            {!compact && (
              <div className="note-actions-row">
                {entry.rawText !== entry.refinedText && (
                  <button
                    type="button"
                    className="btn-link"
                    onClick={() => onToggleRaw(entry.id)}
                  >
                    {expandedRaw ? "Hide raw" : "Raw diff"}
                  </button>
                )}
                <button
                  type="button"
                  className="btn-link"
                  onClick={() => onToggleDismiss(entry)}
                >
                  Dismiss
                </button>
              </div>
            )}
          </div>
          <button
            type="button"
            className={copied ? "copy-tile copy-tile--done" : "copy-tile"}
            title={copied ? "Copied" : "Copy"}
            aria-label={copied ? "Copied" : "Copy transcript"}
            onClick={() => onCopy(entry)}
          >
            {copied ? <CheckIcon /> : <CopyIcon />}
          </button>
        </>
      )}
    </article>
  );
}
