import { isActionEntry } from "../lib/modes";
import { useMemo, useState } from "react";
import { CheckIcon, CopyIcon, UndoIcon } from "./Icons";
import { formatClock, formatReplyForDisplay } from "../lib/format";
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
  actionFeed = false,
  onCopy,
  onToggleRaw,
  onToggleDismiss,
  onDelete,
}: {
  entry: HistoryEntry;
  copied: boolean;
  expandedRaw: boolean;
  compact?: boolean;
  actionFeed?: boolean;
  onCopy: (entry: HistoryEntry) => void;
  onToggleRaw: (id: number) => void;
  onToggleDismiss: (entry: HistoryEntry) => void;
  onDelete?: (id: number) => Promise<void>;
}) {
  const action = isActionEntry(entry);
  const displayText = useMemo(
    () => (action ? formatReplyForDisplay(entry.refinedText) : entry.refinedText),
    [action, entry.refinedText],
  );
  const [deleting, setDeleting] = useState<"idle" | "confirm" | "saving">("idle");
  const deleteAction = onDelete && (deleting === "idle" ? (
    <button type="button" className="btn-link btn-link--danger" onClick={() => setDeleting("confirm")}>
      Delete
    </button>
  ) : (
    <span className="actions-inline" role="group" aria-label="Delete this entry permanently?">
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
      <button type="button" className="btn-link" disabled={deleting === "saving"} onClick={() => setDeleting("idle")}>
        Cancel
      </button>
    </span>
  ));

  return (
    <article className={compact ? "ledger-row ledger-row--compact" : "ledger-row"}>
      {entry.dismissed ? (
        <div className="note-dismissed">
          <span>Hidden from {action ? "AI Action" : "Desk"}.</span>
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
              <span className="tabular">{formatClock(entry.timestampMs)}</span>
              {action && !actionFeed && <strong>· AI Action</strong>}
              {entry.targetApp && <span>· {entry.targetApp}</span>}
              {entry.languageLabel && <span>· {entry.languageLabel}</span>}
            </div>
            {expandedRaw ? (
              <div className="entry-detail">
                <div className="entry-block">
                  <span className="entry-label">{action ? "Result" : "Transcript"}</span>
                  <p className="note-text">{displayText}</p>
                </div>
                <div className="entry-block entry-block--raw">
                  <span className="entry-label">{action ? "Request" : "Original"}</span>
                  <p className="note-raw">{entry.rawText || "No original transcript was saved."}</p>
                </div>
              </div>
            ) : (
              <p className="note-text entry-preview">{displayText.replace(/\s*\n+\s*/g, " ")}</p>
            )}
            <div className="note-actions-row">
              <button
                type="button"
                className="btn-link"
                aria-expanded={expandedRaw}
                onClick={() => onToggleRaw(entry.id)}
              >
                {expandedRaw ? "Collapse" : "Expand"}
              </button>
              <button
                type="button"
                className="btn-link"
                data-tip="Restore hidden entries in History."
                onClick={() => onToggleDismiss(entry)}
              >
                Hide
              </button>
              {deleteAction}
            </div>
          </div>
          <button
            type="button"
            className={copied ? "copy-tile copy-tile--done" : "copy-tile"}
            aria-label={copied ? "Copied" : action ? "Copy reply" : "Copy transcript"}
            data-tip={copied ? "Copied" : action ? "Copy full reply" : "Copy transcript"}
            onClick={() => onCopy(entry)}
          >
            {copied ? <CheckIcon /> : <CopyIcon />}
          </button>
        </>
      )}
    </article>
  );
}
