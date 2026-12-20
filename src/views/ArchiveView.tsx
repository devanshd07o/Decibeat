import { useMemo } from "react";
import { DownloadIcon, SearchIcon } from "../components/Icons";
import { TimelineRow } from "../components/TimelineRow";
import { dateBucket } from "../lib/format";
import type { HistoryEntry } from "../types";

export function ArchiveView({
  history,
  search,
  lang,
  copiedId,
  expandedRawId,
  onSearchChange,
  onLangChange,
  onExport,
  onDelete,
  onCopy,
  onToggleRaw,
  onToggleDismiss,
}: {
  history: HistoryEntry[];
  search: string;
  lang: string;
  copiedId: number | null;
  expandedRawId: number | null;
  onSearchChange: (val: string) => void;
  onLangChange: (val: string) => void;
  onExport: () => void;
  onDelete: (id: number) => Promise<void>;
  onCopy: (entry: HistoryEntry) => void;
  onToggleRaw: (id: number) => void;
  onToggleDismiss: (entry: HistoryEntry) => void;
}) {
  const grouped = useMemo(() => {
    const q = search.trim().toLowerCase();
    const filtered = history.filter((h) => {
      if (lang !== "all" && h.languageLabel !== lang) return false;
      if (!q) return true;
      return (
        h.refinedText.toLowerCase().includes(q) ||
        h.rawText.toLowerCase().includes(q) ||
        h.targetApp.toLowerCase().includes(q)
      );
    });
    const groups: { label: string; items: HistoryEntry[] }[] = [];
    for (const item of filtered) {
      const bucket = dateBucket(item.timestampMs);
      const last = groups[groups.length - 1];
      if (last && last.label === bucket) {
        last.items.push(item);
      } else {
        groups.push({ label: bucket, items: [item] });
      }
    }
    return groups;
  }, [history, search, lang]);

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Captures</h1>
          <p className="view-sub">
            Find past dictations or restore ones you dismissed.
          </p>
        </div>
        <div className="actions-inline">
          <button type="button" className="btn" onClick={onExport}>
            <DownloadIcon />
            Save as file
          </button>
        </div>
      </div>

      <div className="toolbar">
        <div className="search-wrap">
          <span className="search-icon">
            <SearchIcon />
          </span>
          <input
            type="search"
            className="search-input"
            value={search}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder="Search dictations or apps…"
          />
        </div>
        <div className="filter-tabs" role="group" aria-label="Filter by language">
          {["all", "Hi-En", "ह-En", "EN", "हिं"].map((code) => (
            <button
              key={code}
              type="button"
              className={
                lang === code ? "filter-btn filter-btn--active" : "filter-btn"
              }
              onClick={() => onLangChange(code)}
            >
              {code === "all" ? "All" : code}
            </button>
          ))}
        </div>
      </div>

      {grouped.length === 0 ? (
        <div className="timeline">
          <p className="empty-state">No matching dictations.</p>
        </div>
      ) : (
        grouped.map((group) => (
          <section key={group.label}>
            <h2 className="group-label">{group.label}</h2>
            <div className="timeline">
              {group.items.map((entry) => (
                <TimelineRow
                  key={entry.id}
                  entry={entry}
                  copied={copiedId === entry.id}
                  expandedRaw={expandedRawId === entry.id}
                  onCopy={onCopy}
                  onToggleRaw={onToggleRaw}
                  onToggleDismiss={onToggleDismiss}
                  onDelete={onDelete}
                />
              ))}
            </div>
          </section>
        ))
      )}
    </>
  );
}
