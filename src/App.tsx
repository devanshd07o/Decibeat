import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  BarChartIcon,
  BookOpenIcon,
  CheckIcon,
  CircleAlertIcon,
  ClockIcon,
  FileTextIcon,
  GridIcon,
  PanelLeftIcon,
  ScissorsIcon,
  SettingsIcon,
  ShuffleIcon,
  UndoIcon,
  WandIcon,
} from "./components/Icons";
import { TitleBar } from "./components/TitleBar";
import decibeatLogo from "./assets/decibeat-logo.png";
import { EMPTY_WORKSPACE, formatError } from "./lib/format";
import { ArchiveView } from "./views/ArchiveView";
import { DictionaryView } from "./views/DictionaryView";
import { EngineView } from "./views/EngineView";
import { SnippetsView } from "./views/SnippetsView";
import { StudioView } from "./views/StudioView";
import { StylesView } from "./views/StylesView";
import { UpcomingView } from "./views/UpcomingView";
import type {
  AppSettings,
  AppStyleProfile,
  BootstrapPayload,
  ConnectionTestResult,
  DictationStatus,
  HistoryEntry,
  VaultStatus,
  ViewId,
  WorkspaceSnapshot,
} from "./types";

const PRIMARY_NAV: { id: ViewId; label: string; icon: typeof GridIcon }[] = [
  { id: "studio", label: "Desk", icon: GridIcon },
  { id: "archive", label: "Captures", icon: ClockIcon },
  { id: "dictionary", label: "Lexicon", icon: BookOpenIcon },
  { id: "snippets", label: "Macros", icon: ScissorsIcon },
  { id: "styles", label: "Tones", icon: WandIcon },
];

const PLANNED_NAV: {
  id: "insights" | "scratchpad" | "transforms";
  label: string;
  icon: typeof GridIcon;
}[] = [
  { id: "insights", label: "Pulse", icon: BarChartIcon },
  { id: "scratchpad", label: "Drafts", icon: FileTextIcon },
  { id: "transforms", label: "Rewrite", icon: ShuffleIcon },
];

const VALID_VIEWS = new Set<ViewId>([
  "studio",
  "archive",
  "dictionary",
  "snippets",
  "styles",
  "insights",
  "scratchpad",
  "transforms",
  "engine",
]);

export default function App() {
  const [view, setView] = useState<ViewId>("studio");
  const [sidebarPinned, setSidebarPinned] = useState(false);
  const [sidebarHover, setSidebarHover] = useState(false);
  const suppressHoverRef = useRef(false);
  const leaveTimerRef = useRef<number | null>(null);
  const sidebarOpen = sidebarPinned || sidebarHover;

  const handleToggleSidebar = useCallback(() => {
    if (leaveTimerRef.current !== null) {
      window.clearTimeout(leaveTimerRef.current);
      leaveTimerRef.current = null;
    }
    if (sidebarPinned || sidebarHover) {
      setSidebarPinned(false);
      setSidebarHover(false);
      suppressHoverRef.current = true;
    } else {
      suppressHoverRef.current = false;
      setSidebarPinned(true);
    }
  }, [sidebarPinned, sidebarHover]);

  const handleSidebarEnter = useCallback(() => {
    if (leaveTimerRef.current !== null) {
      window.clearTimeout(leaveTimerRef.current);
      leaveTimerRef.current = null;
    }
    if (!suppressHoverRef.current) {
      setSidebarHover(true);
    }
  }, []);

  const handleSidebarLeave = useCallback(() => {
    suppressHoverRef.current = false;
    if (leaveTimerRef.current !== null) {
      window.clearTimeout(leaveTimerRef.current);
    }
    leaveTimerRef.current = window.setTimeout(() => {
      setSidebarHover(false);
      leaveTimerRef.current = null;
    }, 110);
  }, []);

  useEffect(() => {
    return () => {
      if (leaveTimerRef.current !== null) {
        window.clearTimeout(leaveTimerRef.current);
      }
    };
  }, []);

  const [data, setData] = useState<BootstrapPayload | null>(null);
  const [status, setStatus] = useState<DictationStatus | null>(null);
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot>(EMPTY_WORKSPACE);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [vault, setVault] = useState<VaultStatus | null>(null);
  const [autostart, setAutostart] = useState(false);

  const [geminiKeyDraft, setGeminiKeyDraft] = useState("");
  const [groqKeyDraft, setGroqKeyDraft] = useState("");
  const [groqSttDraft, setGroqSttDraft] = useState("");
  const [archiveSearch, setArchiveSearch] = useState("");
  const [archiveLang, setArchiveLang] = useState("all");
  const [dictInput, setDictInput] = useState("");
  const [dictFilter, setDictFilter] = useState("");
  const [snipTrigger, setSnipTrigger] = useState("");
  const [snipExpansion, setSnipExpansion] = useState("");
  const [styleName, setStyleName] = useState("");
  const [styleKeywords, setStyleKeywords] = useState("");
  const [styleInstruction, setStyleInstruction] = useState("");

  const [busy, setBusy] = useState<string | null>(null);
  const [uiError, setUiError] = useState<string | null>(null);
  const [uiNotice, setUiNotice] = useState<string | null>(null);
  const [geminiTest, setGeminiTest] = useState<ConnectionTestResult | null>(null);
  const [groqTest, setGroqTest] = useState<ConnectionTestResult | null>(null);
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [expandedRawId, setExpandedRawId] = useState<number | null>(null);
  const [recordSeconds, setRecordSeconds] = useState(0);

  const applyBootstrap = useCallback((payload: BootstrapPayload) => {
    setData(payload);
    setStatus(payload.status);
    setWorkspace(payload.workspace);
    setSettings(payload.settings);
    setVault(payload.vault);
    setAutostart(payload.autostartEnabled);
    setGroqSttDraft(payload.settings.groqSttModel);
  }, []);

  useEffect(() => {
    let active = true;
    invoke<BootstrapPayload>("get_bootstrap")
      .then((payload) => {
        if (active) applyBootstrap(payload);
      })
      .catch((err) => {
        if (active) setUiError(`Failed to initialize Decibeat: ${formatError(err)}`);
      });

    const unlistenStatus = listen<DictationStatus>("decibeat://status", (event) => {
      if (active) setStatus(event.payload);
    });
    const unlistenWorkspace = listen<WorkspaceSnapshot>(
      "decibeat://workspace",
      (event) => {
        if (active) setWorkspace(event.payload);
      },
    );
    const unlistenNavigate = listen<string>("decibeat://navigate", (event) => {
      if (active && VALID_VIEWS.has(event.payload as ViewId)) {
        setView(event.payload as ViewId);
      }
    });

    return () => {
      active = false;
      void unlistenStatus.then((fn) => fn());
      void unlistenWorkspace.then((fn) => fn());
      void unlistenNavigate.then((fn) => fn());
    };
  }, [applyBootstrap]);

  useEffect(() => {
    if (status?.phase !== "recording") {
      setRecordSeconds(0);
      return;
    }
    const baseMs = status.recordingElapsedMs;
    const startWall = Date.now();
    setRecordSeconds(Math.floor(baseMs / 1000));
    const timer = window.setInterval(() => {
      setRecordSeconds(Math.floor((baseMs + (Date.now() - startWall)) / 1000));
    }, 500);
    return () => window.clearInterval(timer);
  }, [status?.phase, status?.recordingElapsedMs]);

  const flashNotice = useCallback((msg: string) => {
    setUiNotice(msg);
    window.setTimeout(() => setUiNotice((curr) => (curr === msg ? null : curr)), 2600);
  }, []);

  const persistSettings = useCallback(
    async (patch: Partial<AppSettings>, notice?: string) => {
      if (!settings) return;
      const next = { ...settings, ...patch };
      setUiError(null);
      setBusy("settings");
      try {
        const saved = await invoke<AppSettings>("save_settings", { settings: next });
        setSettings(saved);
        if (notice) flashNotice(notice);
      } catch (err) {
        setUiError(formatError(err));
      } finally {
        setBusy(null);
      }
    },
    [settings, flashNotice],
  );

  const handleSaveKeys = useCallback(
    async (provider: "gemini" | "groq", draft: string) => {
      const trimmed = draft.trim();
      if (!trimmed) return;
      setUiError(null);
      if (provider === "gemini") setGeminiTest(null);
      else setGroqTest(null);
      setBusy(`save-${provider}`);
      try {
        const updated = await invoke<VaultStatus>("save_api_keys", {
          provider,
          rawKeys: trimmed,
        });
        setVault(updated);
        if (provider === "gemini") setGeminiKeyDraft("");
        else setGroqKeyDraft("");
        const ks = provider === "gemini" ? updated.gemini : updated.groq;
        flashNotice(
          `Saved ${ks.keyCount} ${provider === "groq" ? "Groq" : "Gemini"} key${ks.keyCount === 1 ? "" : "s"} securely.`,
        );
      } catch (err) {
        setUiError(formatError(err));
      } finally {
        setBusy(null);
      }
    },
    [flashNotice],
  );

  const handleClearKeys = useCallback(
    async (provider: "gemini" | "groq") => {
      setUiError(null);
      if (provider === "gemini") setGeminiTest(null);
      else setGroqTest(null);
      setBusy(`clear-${provider}`);
      try {
        const updated = await invoke<VaultStatus>("clear_api_keys", { provider });
        setVault(updated);
        flashNotice(`Cleared ${provider === "groq" ? "Groq" : "Gemini"} vault key(s).`);
      } catch (err) {
        setUiError(formatError(err));
      } finally {
        setBusy(null);
      }
    },
    [flashNotice],
  );

  const handleTest = useCallback(async (provider: "gemini" | "groq") => {
    setUiError(null);
    setBusy(`test-${provider}`);
    if (provider === "gemini") setGeminiTest(null);
    else setGroqTest(null);
    try {
      const res = await invoke<ConnectionTestResult>("test_api_connection", { provider });
      if (provider === "gemini") setGeminiTest(res);
      else setGroqTest(res);
    } catch (err) {
      setUiError(formatError(err));
    } finally {
      setBusy(null);
    }
  }, []);

  const handleCopy = useCallback(async (entry: HistoryEntry) => {
    try {
      await navigator.clipboard.writeText(entry.refinedText);
      setCopiedId(entry.id);
      window.setTimeout(() => setCopiedId((c) => (c === entry.id ? null : c)), 1500);
    } catch (err) {
      setUiError(`Copy failed: ${formatError(err)}`);
    }
  }, []);

  const handleToggleDismiss = useCallback(async (entry: HistoryEntry) => {
    try {
      const snap = await invoke<WorkspaceSnapshot>("set_history_dismissed", {
        id: entry.id,
        dismissed: !entry.dismissed,
      });
      setWorkspace(snap);
    } catch (err) {
      setUiError(formatError(err));
    }
  }, []);

  const handleExport = useCallback(() => {
    const active = workspace.history.filter((h) => !h.dismissed);
    if (active.length === 0) {
      flashNotice("No active transcripts to export.");
      return;
    }
    const md = active
      .map(
        (h) =>
          `### ${new Date(h.timestampMs).toLocaleString()} (${h.languageLabel} · ${h.targetApp})\n\n${h.refinedText}\n`,
      )
      .join("\n---\n\n");
    const blob = new Blob([`# Decibeat Transcript Archive\n\n${md}`], {
      type: "text/markdown;charset=utf-8",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "decibeat-archive.md";
    a.click();
    URL.revokeObjectURL(url);
    flashNotice(`Exported ${active.length} transcripts.`);
  }, [workspace.history, flashNotice]);

  const handleAddDictWord = useCallback(async () => {
    if (!settings) return;
    const additions = dictInput
      .split(/[,\n]/)
      .map((w) => w.trim())
      .filter((w) => w.length > 0 && !settings.dictionary.includes(w));
    if (additions.length === 0) {
      setDictInput("");
      return;
    }
    await persistSettings(
      { dictionary: [...settings.dictionary, ...additions] },
      `Added ${additions.length} term${additions.length === 1 ? "" : "s"}.`,
    );
    setDictInput("");
  }, [settings, dictInput, persistSettings]);

  const handleAddSnippet = useCallback(async () => {
    setUiError(null);
    try {
      const snap = await invoke<WorkspaceSnapshot>("add_snippet", {
        trigger: snipTrigger,
        expansion: snipExpansion,
      });
      setWorkspace(snap);
      setSnipTrigger("");
      setSnipExpansion("");
      flashNotice("Snippet added.");
    } catch (err) {
      setUiError(formatError(err));
    }
  }, [snipTrigger, snipExpansion, flashNotice]);

  const handleAddStyle = useCallback(async () => {
    setUiError(null);
    try {
      const snap = await invoke<WorkspaceSnapshot>("upsert_style", {
        id: null,
        name: styleName,
        appKeywords: styleKeywords,
        instruction: styleInstruction,
        enabled: true,
      });
      setWorkspace(snap);
      setStyleName("");
      setStyleKeywords("");
      setStyleInstruction("");
      flashNotice("Style profile added.");
    } catch (err) {
      setUiError(formatError(err));
    }
  }, [styleName, styleKeywords, styleInstruction, flashNotice]);

  const handleToggleStyle = useCallback(async (st: AppStyleProfile) => {
    try {
      const snap = await invoke<WorkspaceSnapshot>("upsert_style", {
        id: st.id,
        name: st.name,
        appKeywords: st.appKeywords,
        instruction: st.instruction,
        enabled: !st.enabled,
      });
      setWorkspace(snap);
    } catch (err) {
      setUiError(formatError(err));
    }
  }, []);

  const handleToggleAutostart = useCallback(async () => {
    setUiError(null);
    setBusy("autostart");
    try {
      const enabled = await invoke<boolean>("set_autostart_enabled", {
        enabled: !autostart,
      });
      setAutostart(enabled);
      flashNotice(enabled ? "Start with Windows enabled." : "Start with Windows disabled.");
    } catch (err) {
      setUiError(formatError(err));
    } finally {
      setBusy(null);
    }
  }, [autostart, flashNotice]);

  const phase = status?.phase ?? "idle";
  const activeError = uiError ?? status?.lastError ?? null;
  const anyReady =
    Boolean(vault?.gemini.configured) ||
    (Boolean(settings?.groqEnabled) &&
      Boolean(vault?.groq.configured) &&
      Boolean(settings?.groqSttModel.trim()));

  return (
    <div className="window-root">
      <TitleBar
        sidebarOpen={sidebarOpen}
        onToggleSidebar={handleToggleSidebar}
        onError={(msg) => setUiError(msg)}
      />
      <div
        className={sidebarOpen ? "app-shell app-shell--open" : "app-shell"}
      >
        <aside
          className={sidebarOpen ? "sidebar sidebar--open" : "sidebar sidebar--collapsed"}
          aria-label="Workspace navigation"
          onMouseEnter={handleSidebarEnter}
          onMouseLeave={handleSidebarLeave}
        >
        <div className="sidebar-top">
          <div className="brand-row">
            <div className="brand">
              <img
                src={decibeatLogo}
                alt="Decibeat"
                width={28}
                height={28}
                className="brand-logo"
              />
              <span className="brand-wordmark side-label-text">Decibeat</span>
            </div>
            <button
              type="button"
              className={sidebarPinned ? "pin-btn pin-btn--active" : "pin-btn"}
              title={sidebarPinned ? "Collapse sidebar" : "Keep sidebar open"}
              aria-label={sidebarPinned ? "Collapse sidebar" : "Keep sidebar open"}
              aria-pressed={sidebarPinned}
              onClick={handleToggleSidebar}
            >
              <PanelLeftIcon />
            </button>
          </div>

          <nav className="side-nav" aria-label="Primary sections">
            {PRIMARY_NAV.map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                type="button"
                title={label}
                aria-label={label}
                data-tip={label}
                className={view === id ? "side-btn side-btn--active" : "side-btn"}
                aria-current={view === id ? "page" : undefined}
                onClick={() => setView(id)}
              >
                <span className="side-ico"><Icon /></span>
                <span className="side-label-text">{label}</span>
              </button>
            ))}
          </nav>

          <div className="side-group">
            <span className="side-label side-label-text">Lab</span>
            <nav className="side-nav" aria-label="Planned features">
              {PLANNED_NAV.map(({ id, label, icon: Icon }) => (
                <button
                  key={id}
                  type="button"
                  title={label}
                  aria-label={label}
                  data-tip={label}
                  className={
                    view === id
                      ? "side-btn side-btn--future side-btn--active"
                      : "side-btn side-btn--future"
                  }
                  onClick={() => setView(id)}
                >
                  <span className="side-ico"><Icon /></span>
                  <span className="side-label-text">{label}</span>
                  <span className="future-dot" aria-hidden="true" />
                </button>
              ))}
            </nav>
          </div>
        </div>

        <div className="sidebar-bottom">
          <div className="side-rule" aria-hidden="true" />
          <button
            type="button"
            title="Preferences"
            aria-label="Preferences"
            data-tip="Preferences"
            className={view === "engine" ? "side-btn side-btn--active" : "side-btn"}
            aria-current={view === "engine" ? "page" : undefined}
            onClick={() => setView("engine")}
          >
            <span className="side-ico"><SettingsIcon /></span>
            <span className="side-label-text">Preferences</span>
          </button>
        </div>
      </aside>

      <main className="workspace">
        <div key={view} className="view-stage">
        {!anyReady && view === "studio" && (
          <div className="callout callout--warn" role="status">
            <span className="callout-text">
              Add a Gemini or Groq key in Preferences to activate dictation.
            </span>
            <button
              type="button"
              className="btn btn--primary"
              onClick={() => setView("engine")}
            >
              Open Preferences
            </button>
          </div>
        )}

        {activeError && (
          <div className="callout callout--error" role="alert">
            <span className="callout-text">
              <CircleAlertIcon />
              {activeError}
            </span>
            {status?.canRetryLast && (
              <div className="actions-inline">
                <button
                  type="button"
                  className="btn btn--primary"
                  onClick={() => void invoke("retry_last_dictation")}
                >
                  <UndoIcon />
                  Retry Last
                </button>
                <button
                  type="button"
                  className="btn"
                  onClick={() => void invoke("discard_failed_audio")}
                >
                  Discard
                </button>
              </div>
            )}
          </div>
        )}

        {uiNotice && (
          <div className="callout callout--ok" role="status">
            <span className="callout-text">
              <CheckIcon />
              {uiNotice}
            </span>
          </div>
        )}

        {view === "studio" && (
          <StudioView
            phase={phase}
            anyReady={anyReady}
            recordSeconds={recordSeconds}
            status={status}
            settings={settings}
            workspace={workspace}
            busy={busy}
            copiedId={copiedId}
            expandedRawId={expandedRawId}
            onToggleDictation={() =>
              void invoke("toggle_dictation").catch((e) => setUiError(formatError(e)))
            }
            onCancelDictation={() => void invoke("cancel_dictation")}
            onPersistSettings={(patch, notice) => void persistSettings(patch, notice)}
            onOpenView={setView}
            onSearchJump={setArchiveSearch}
            onToggleStyle={(st) => void handleToggleStyle(st)}
            onCopy={(entry) => void handleCopy(entry)}
            onToggleRaw={(id) =>
              setExpandedRawId((curr) => (curr === id ? null : id))
            }
            onToggleDismiss={(entry) => void handleToggleDismiss(entry)}
          />
        )}

        {view === "archive" && (
          <ArchiveView
            history={workspace.history}
            search={archiveSearch}
            lang={archiveLang}
            copiedId={copiedId}
            expandedRawId={expandedRawId}
            onSearchChange={setArchiveSearch}
            onLangChange={setArchiveLang}
            onExport={handleExport}
            onCopy={(entry) => void handleCopy(entry)}
            onToggleRaw={(id) =>
              setExpandedRawId((curr) => (curr === id ? null : id))
            }
            onToggleDismiss={(entry) => void handleToggleDismiss(entry)}
          />
        )}

        {view === "dictionary" && settings && (
          <DictionaryView
            words={settings.dictionary}
            dictInput={dictInput}
            dictFilter={dictFilter}
            busy={busy}
            onInputChange={setDictInput}
            onFilterChange={setDictFilter}
            onAdd={() => void handleAddDictWord()}
            onRemove={(word) =>
              void persistSettings({
                dictionary: settings.dictionary.filter((w) => w !== word),
              })
            }
          />
        )}

        {view === "snippets" && (
          <SnippetsView
            snippets={workspace.snippets}
            trigger={snipTrigger}
            expansion={snipExpansion}
            onTriggerChange={setSnipTrigger}
            onExpansionChange={setSnipExpansion}
            onAdd={() => void handleAddSnippet()}
            onDelete={(id) =>
              void invoke<WorkspaceSnapshot>("delete_snippet", { id })
                .then(setWorkspace)
                .catch((e) => setUiError(formatError(e)))
            }
          />
        )}

        {view === "styles" && (
          <StylesView
            styles={workspace.styles}
            styleName={styleName}
            styleKeywords={styleKeywords}
            styleInstruction={styleInstruction}
            onNameChange={setStyleName}
            onKeywordsChange={setStyleKeywords}
            onInstructionChange={setStyleInstruction}
            onAdd={() => void handleAddStyle()}
            onToggle={(st) => void handleToggleStyle(st)}
            onDelete={(id) =>
              void invoke<WorkspaceSnapshot>("delete_style", { id })
                .then(setWorkspace)
                .catch((e) => setUiError(formatError(e)))
            }
          />
        )}

        {(view === "insights" || view === "scratchpad" || view === "transforms") && (
          <UpcomingView view={view} onBack={setView} />
        )}

        {view === "engine" && settings && (
          <EngineView
            data={data}
            settings={settings}
            vault={vault}
            autostart={autostart}
            groqKeyDraft={groqKeyDraft}
            geminiKeyDraft={geminiKeyDraft}
            groqSttDraft={groqSttDraft}
            busy={busy}
            groqTest={groqTest}
            geminiTest={geminiTest}
            onGroqKeyChange={setGroqKeyDraft}
            onGeminiKeyChange={setGeminiKeyDraft}
            onGroqSttChange={setGroqSttDraft}
            onPersistSettings={(patch, notice) => void persistSettings(patch, notice)}
            onSaveKeys={(provider, raw) => void handleSaveKeys(provider, raw)}
            onClearKeys={(provider) => void handleClearKeys(provider)}
            onTest={(provider) => void handleTest(provider)}
            onToggleAutostart={() => void handleToggleAutostart()}
            onPurgeDismissed={() =>
              void invoke<WorkspaceSnapshot>("clear_history", { dismissedOnly: true })
                .then((snap) => {
                  setWorkspace(snap);
                  flashNotice("Purged dismissed items.");
                })
                .catch((e) => setUiError(formatError(e)))
            }
            onClearArchive={() =>
              void invoke<WorkspaceSnapshot>("clear_history", { dismissedOnly: false })
                .then((snap) => {
                  setWorkspace(snap);
                  flashNotice("Cleared entire archive.");
                })
                .catch((e) => setUiError(formatError(e)))
            }
            onHideToTray={() =>
              void invoke("close_to_tray").catch((e) => setUiError(formatError(e)))
            }
            onQuit={() => void invoke("quit_app")}
          />
        )}
        </div>
      </main>
      </div>
    </div>
  );
}
