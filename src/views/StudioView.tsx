import { useMemo, useRef, useState } from "react";
import { AcousticStage } from "../components/AcousticStage";
import { CodeIcon, MailIcon, MessageIcon, SearchIcon } from "../components/Icons";
import { Slogan } from "../components/Slogan";
import { PetClub } from "../components/PetClub";
import { TimelineRow } from "../components/TimelineRow";
import type {
  AppSettings,
  AppStyleProfile,
  Capabilities,
  DictationPhase,
  DictationStatus,
  HistoryEntry,
  ViewId,
  WorkspaceSnapshot,
} from "../types";

const DAY_LETTERS = ["S", "M", "T", "W", "T", "F", "S"];

function countWords(text: string): number {
  const trimmed = text.trim();
  return trimmed ? trimmed.split(/\s+/).length : 0;
}

function toneIcon(name: string) {
  const lower = name.toLowerCase();
  if (lower.includes("mail") || lower.includes("doc")) return MailIcon;
  if (lower.includes("code") || lower.includes("term") || lower.includes("dev")) return CodeIcon;
  return MessageIcon;
}

function toneShortName(name: string): string {
  const lower = name.toLowerCase();
  if (lower.includes("messag") || lower.includes("chat")) return "Chat";
  if (lower.includes("mail") || lower.includes("doc")) return "Email";
  if (lower.includes("code") || lower.includes("term")) return "Code";
  return name.split(/\s+/)[0] ?? name;
}

export function StudioView({
  phase,
  anyReady,
  capabilities,
  recordSeconds,
  status,
  settings,
  workspace,
  onPets,
  busy,
  copiedId,
  expandedRawId,
  onToggleDictation,
  onCancelDictation,
  onPersistSettings,
  onOpenView,
  onSearchJump,
  onToggleStyle,
  onCopy,
  onToggleRaw,
  onToggleDismiss,
}: {
  phase: DictationPhase;
  anyReady: boolean;
  capabilities: Capabilities;
  recordSeconds: number;
  status: DictationStatus | null;
  settings: AppSettings | null;
  workspace: WorkspaceSnapshot;
  onPets: (pets: NonNullable<WorkspaceSnapshot["pets"]>) => void;
  busy: string | null;
  copiedId: number | null;
  expandedRawId: number | null;
  onToggleDictation: () => void;
  onCancelDictation: () => void;
  onPersistSettings: (patch: Partial<AppSettings>, notice?: string) => void;
  onOpenView: (view: ViewId) => void;
  onSearchJump: (query: string) => void;
  onToggleStyle: (st: AppStyleProfile) => void;
  onCopy: (entry: HistoryEntry) => void;
  onToggleRaw: (id: number) => void;
  onToggleDismiss: (entry: HistoryEntry) => void;
}) {
  const weeklyBars = useMemo(() => {
    const now = new Date();
    const startToday = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate(),
    ).getTime();
    const buckets = Array.from({ length: 7 }, (_, idx) => {
      const offsetDays = 6 - idx;
      const dayStart = startToday - offsetDays * 86_400_000;
      const dayEnd = dayStart + 86_400_000;
      const d = new Date(dayStart);
      const epochDay = Math.floor(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86_400_000);
      const label = DAY_LETTERS[d.getDay()] ?? "";
      return { dayStart, dayEnd, epochDay, label, words: 0, isToday: offsetDays === 0 };
    });
    const ledger = workspace.dailyWords;
    if (ledger && Object.keys(ledger).length > 0) {
      for (const b of buckets) {
        b.words = ledger[String(b.epochDay)] ?? 0;
      }
    } else {
      for (const h of workspace.history) {
        if (h.dismissed) continue;
        for (const b of buckets) {
          if (h.timestampMs >= b.dayStart && h.timestampMs < b.dayEnd) {
            b.words += countWords(h.refinedText);
            break;
          }
        }
      }
    }
    const maxWords = Math.max(...buckets.map((b) => b.words), 1);
    const totalWeekWords = buckets.reduce((acc, b) => acc + b.words, 0);
    return { buckets, maxWords, totalWeekWords };
  }, [workspace.history]);

  const notesRef = useRef<HTMLDivElement>(null);
  const [showTop, setShowTop] = useState(false);

  const recentNotes = useMemo(
    () => workspace.history.filter((h) => !h.dismissed),
    [workspace.history],
  );

  const scrollToTop = () => {
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    notesRef.current?.scrollTo({ top: 0, behavior: reduced ? "auto" : "smooth" });
  };

  const openHistory = () => { onSearchJump(""); onOpenView("archive"); };
  const primaryStyles = workspace.styles.slice(0, 3);

  return (
    <div className="studio-grid">
      <section className="feed-pane" aria-label="Recent dictations">
        <div className="greet-block">
          <Slogan />
          {anyReady ? (
            <div className="desk-stats">
              <span><b>{weeklyBars.buckets[6].words.toLocaleString()}</b> words today</span>
              <span><b>{workspace.stats.totalSessions ?? 0}</b> dictations</span>
              <span data-tip="Estimated typing time saved"><b>{workspace.stats.estimatedMinutesSaved ?? 0}</b> min saved</span>
            </div>
          ) : <p className="greet-sub">Set up voice typing to get started.</p>}
        </div>

        <button
          type="button"
          className="search-trigger"
          onClick={openHistory}
        >
          <SearchIcon />
          <span>Search dictations or apps…</span>
        </button>

        <div className="recent-head">
          <h2>Recent dictations</h2>
          <div className="actions-inline">
            {showTop && (
              <button type="button" className="btn-back-top" onClick={scrollToTop}>
                ↑ Top
              </button>
            )}
            <button className="btn-link" onClick={openHistory}>View all →</button>
          </div>
        </div>
        <div
          ref={notesRef}
          className="notes-stack"
          onScroll={(e) => setShowTop(e.currentTarget.scrollTop > 120)}
        >
          {recentNotes.length === 0 ? (
            <div className="glass-card empty-card">
              <p className="empty-title">No dictations yet</p>
              <p className="empty-copy">
                Click where you want to type and press <strong>{settings?.hotkey ?? "Ctrl+Shift+Space"}</strong>{" "}
                to start.
              </p>
            </div>
          ) : (
            recentNotes.map((entry) => (
              <TimelineRow
                key={entry.id}
                entry={entry}
                copied={copiedId === entry.id}
                expandedRaw={expandedRawId === entry.id}
                compact
                onCopy={onCopy}
                onToggleRaw={onToggleRaw}
                onToggleDismiss={onToggleDismiss}
              />
            ))
          )}
        </div>
      </section>

      <aside className="command-deck" aria-label="Voice typing">
        <AcousticStage
          phase={phase}
          mode={settings?.activeMode ?? "dictate"}
          actionModeReady={capabilities.actionModeReady}
          computerUseReady={capabilities.computerUseReady}
          audioLevel={status?.audioLevel ?? 0}
          recordSeconds={recordSeconds}
          hotkey={settings?.hotkey ?? "Ctrl+Shift+Space"}
          languageMode={settings?.languageMode ?? "hinglish_roman"}
          busy={!settings || busy === "settings"}
          activeStyleName={status?.activeStyleName ?? null}
          onToggleDictation={onToggleDictation}
          onCancelDictation={onCancelDictation}
          onSelectLanguage={(mode) => onPersistSettings({ languageMode: mode })}
          onSelectMode={(mode) => onPersistSettings({ activeMode: mode })}
        />

        <div className="rhythm-card">
          <div className="rhythm-head">
            <div>
              <span className="rhythm-val">
                {weeklyBars.totalWeekWords.toLocaleString()}
              </span>
              <span className="rhythm-label">words</span>
            </div>
            <span className="rhythm-meta">Last 7 days</span>
          </div>

          <div className="bars-7" aria-hidden="true">
            {weeklyBars.buckets.map((b, idx) => {
              const pct = b.words > 0 ? Math.max(16, Math.round((b.words / weeklyBars.maxWords) * 100)) : 12;
              return (
                <div key={b.dayStart} className="bar-slot" data-tip={`${new Date(b.dayStart).toLocaleDateString(undefined, { weekday: "long" })} · ${b.words} words`}>
                  <div
                    className={
                      b.isToday && b.words > 0
                        ? "bar-fill bar-fill--today"
                        : b.words > 0
                          ? "bar-fill bar-fill--active"
                          : "bar-fill"
                    }
                    style={{ height: `${pct}%`, animationDelay: `${idx * 45}ms` }}
                  />
                  <span className={b.isToday ? "bar-day bar-day--today" : "bar-day"}>
                    {b.label}
                  </span>
                </div>
              );
            })}
          </div>
        </div>

        {primaryStyles.length > 0 && (
          <div className="tone-row" role="group" aria-label="Writing tones">
            {primaryStyles.map((st) => {
              const Icon = toneIcon(st.name);
              return (
                <button
                  key={st.id}
                  type="button"
                  className={st.enabled ? "tone-tile tone-tile--on" : "tone-tile"}
                  aria-pressed={st.enabled}
                  onClick={() => onToggleStyle(st)}
                >
                  <Icon />
                  <span>{toneShortName(st.name)}</span>
                </button>
              );
            })}
          </div>
        )}
        {workspace.pets && <PetClub progress={workspace.pets} history={workspace.history} onChange={onPets}
          enabled={!!settings?.overlayEnabled && settings.handleStyle === "bump" && !!settings.petSize}
          onEnable={() => onPersistSettings({ overlayEnabled: true, handleStyle: "bump", petSize: settings?.petSize || 76 })} />}
      </aside>
    </div>
  );
}
