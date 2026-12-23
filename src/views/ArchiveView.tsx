import { useMemo, useState } from "react";
import { DownloadIcon, SearchIcon } from "../components/Icons";
import { TimelineRow } from "../components/TimelineRow";
import { dateBucket } from "../lib/format";
import type { HistoryEntry } from "../types";
import { isActionEntry } from "../lib/modes";

export interface HistoryProps {
  history: HistoryEntry[];
  copiedId: number | null;
  expandedRawId: number | null;
  onDelete: (id: number) => Promise<void>;
  onCopy: (entry: HistoryEntry) => void;
  onToggleRaw: (id: number) => void;
  onToggleDismiss: (entry: HistoryEntry) => void;
}

export function HistoryList({history, copiedId, expandedRawId, onCopy, onToggleRaw, onToggleDismiss, onDelete,
  search, lang = "all", actionsOnly = false}: HistoryProps & {search: string; lang?: string; actionsOnly?: boolean}) {
  const grouped = useMemo(() => {
    const q = search.trim().toLowerCase();
    const filtered = history.filter((h) => {
      if (actionsOnly && (h.dismissed || !isActionEntry(h))) return false;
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
  }, [history, search, lang, actionsOnly]);

  if (!grouped.length) {
    return (
      <div className="empty-inline">
        <p className="empty-state">
          {search.trim() || lang !== "all"
            ? "No matches. Try a different search."
            : actionsOnly
              ? "Your AI replies will appear here. Speak a request to get started."
              : "No entries yet."}
        </p>
      </div>
    );
  }
  return (
    <>
      {grouped.map((group) => (
        <section key={group.label} className="ledger-group">
          <h2 className="group-label">{group.label}</h2>
          <div className="timeline-ledger">
            {group.items.map((entry) => (
              <TimelineRow
                key={entry.id}
                actionFeed={actionsOnly}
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
      ))}
    </>
  );
}

export function ActionHistory(props: HistoryProps) {
  const [search, setSearch] = useState("");
  return (
    <section className="action-history" aria-label="AI Action history">
      <div className="recent-head">
        <h2 className="settings-heading">Recent replies</h2>
      </div>
      <div className="search-wrap">
        <span className="search-icon"><SearchIcon /></span>
        <input
          type="search"
          className="search-input"
          aria-label="Search requests and replies"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          placeholder="Search requests and replies…"
        />
      </div>
      <HistoryList {...props} search={search} actionsOnly />
    </section>
  );
}

export function ArchiveView({search, lang, onSearchChange, onLangChange, onExport, ...props}: HistoryProps & {
  search: string;
  lang: string;
  onSearchChange: (val: string) => void;
  onLangChange: (val: string) => void;
  onExport: () => void;
}) {
  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">History</h1>
          <p className="view-sub">
            Expand a row to compare the original and final text. Save as file includes app titles and all unhidden entries, even outside your search.
          </p>
        </div>
        <div className="actions-inline">
          <button type="button" className="btn" disabled={!props.history.some(item => !item.dismissed)} onClick={onExport}>
            <DownloadIcon />
            Save as file
          </button>
        </div>
      </div>

      <div className="toolbar toolbar--sticky">
        <div className="search-wrap">
          <span className="search-icon">
            <SearchIcon />
          </span>
          <input
            type="search"
            className="search-input"
            aria-label="Search history"
            value={search}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder="Search text or apps…"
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
              aria-pressed={lang === code}
              onClick={() => onLangChange(code)}
            >
              {code === "all" ? "All" : code}
            </button>
          ))}
        </div>
      </div>

      <HistoryList {...props} search={search} lang={lang} />
    </>
  );
}
