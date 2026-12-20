import { useState } from "react";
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
  onDelete,
}: {
  entry: HistoryEntry;
  copied: boolean;
  expandedRaw: boolean;
  compact?: boolean;
  onCopy: (entry: HistoryEntry) => void;
  onToggleRaw: (id: number) => void;
  onToggleDismiss: (entry: HistoryEntry) => void;
  onDelete?: (id: number) => Promise<void>;
}) {
  const [deleting, setDeleting] = useState<"idle" | "confirm" | "saving">("idle");
  const deleteAction = onDelete && (deleting === "idle" ? (
    <button type="button" className="btn-link" onClick={() => setDeleting("confirm")}>
      Delete
    </button>
  ) : (
    <span className="actions-inline" role="group" aria-label="Delete this dictation permanently?">
      Delete permanently?
      <button
        type="button"
        className="btn-link"
        disabled={deleting === "saving"}
        onClick={async () => {
          setDeleting("saving");
          try { await onDelete(entry.id); } finally { setDeleting("idle"); }
        }}
      >
        {deleting === "saving" ? "Deleting…" : "Yes, delete"}
      </button>
      <button type="button" className="btn-link" disabled={deleting === "saving"}
        onClick={() => setDeleting("idle")}>Cancel</button>
    </span>
  ));

  return (
    <article className={compact ? "note-card note-card--compact" : "note-card"}>
      {entry.dismissed ? (
        <div className="note-dismissed">
          <span>Dictation dismissed.</span>
          <button
            type="button"
            className="btn-link"
            onClick={() => onToggleDismiss(entry)}
          >
            <UndoIcon />
            Restore
          </button>
          {deleteAction}
        </div>
      ) : (
        <>
          <div className="note-main">
            <div className="note-meta">
              <span className={langDotClass(entry.languageLabel)} aria-hidden="true" />
              <span>{formatClock(entry.timestampMs)}</span>
              {entry.targetApp && <span>· {entry.targetApp}</span>}
              {!compact && <span>· {entry.languageLabel}</span>}
            </div>
            <p className="note-text">{entry.refinedText}</p>
            {expandedRaw && (
              <p className="note-raw">{entry.rawText || "No original transcript was saved."}</p>
            )}
            <div className="note-actions-row">
              <button type="button" className="btn-link" aria-expanded={expandedRaw}
                onClick={() => onToggleRaw(entry.id)}>
                {expandedRaw ? "Hide original" : "Show original"}
              </button>
              <button type="button" className="btn-link" data-tip="Hide from Desk. Restore in Captures." onClick={() => onToggleDismiss(entry)}>
                Dismiss
              </button>
              {deleteAction}
            </div>
          </div>
          <button
            type="button"
            className={copied ? "copy-tile copy-tile--done" : "copy-tile"}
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
