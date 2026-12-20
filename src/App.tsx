import { useCallback, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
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
  KeyboardIcon,
  ScissorsIcon,
  SettingsIcon,
  ShuffleIcon,
  UndoIcon,
  WandIcon,
} from "./components/Icons";
import { TitleBar } from "./components/TitleBar";
import { ViewStage } from "./components/ViewStage";
import { Tooltip } from "./components/Tooltip";
import wordmark from "./assets/decibeat-wordmark-1x.png";
import wordmark2x from "./assets/decibeat-wordmark-2x.png";
import wordmark4x from "./assets/decibeat-wordmark-ui.png";
import slogan from "./assets/slogan.png";
import petFaces from "./assets/pets.png";
import decibeatLogo from "./assets/decibeat-logo.png";
import {
  EMPTY_CAPABILITIES,
  EMPTY_PROFILE,
  EMPTY_WORKSPACE,
  formatError,
  LANGUAGE_OPTIONS,
} from "./lib/format";
import { ArchiveView } from "./views/ArchiveView";
import { DictionaryView } from "./views/DictionaryView";
import { EngineView } from "./views/EngineView";
import { ShortcutsView } from "./views/ShortcutsView";
import { SnippetsView } from "./views/SnippetsView";
import { StudioView } from "./views/StudioView";
import { StylesView } from "./views/StylesView";
import { UpcomingView } from "./views/UpcomingView";
import type {
  AppSettings,
  AppStyleProfile,
  BootstrapPayload,
  Capabilities,
  ConnectionTestResult,
  DictationStatus,
  HistoryEntry,
  PendingControlPlan,
  PersonalProfile,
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
  { id: "shortcuts", label: "Shortcuts", icon: KeyboardIcon },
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
  "shortcuts",
  "insights",
  "scratchpad",
  "transforms",
  "engine",
]);

export default function App() {
  const [view, setView] = useState<ViewId>(() => (window as Window & {__decibeatView?: ViewId}).__decibeatView ?? "studio");
  const [pinned, setPinned] = useState<boolean | null>(null);
  const workspaceRef = useRef<HTMLElement>(null);
  const noticeTimerRef = useRef<number | null>(null);
  const lastCaptureIdRef = useRef<number | null>(null);
  const lastSettingsRef = useRef<AppSettings | null>(null);
  const toggleSidebar = useCallback(() => {
    const pane = workspaceRef.current;
    if (!pane) return;
    const width = pane.getBoundingClientRect().width;
    flushSync(() => setPinned(open => !open));
    pane.getAnimations().forEach(a => a.cancel());
    if (pane.offsetWidth && matchMedia("(min-width:821px) and (prefers-reduced-motion:no-preference)").matches) {
      pane.animate([{transform: `scaleX(${width / pane.offsetWidth})`}, {transform: "none"}],
        {duration: 145, easing: "cubic-bezier(.2,.8,.25,1)"});
    }
  }, []);
  useEffect(() => {
    if (pinned !== null) return;
    const timer = setTimeout(toggleSidebar, 1000);
    return () => clearTimeout(timer);
  }, [pinned, toggleSidebar]);

  const [assetsReady, setAssetsReady] = useState(false);
  const [data, setData] = useState<BootstrapPayload | null>(null);
  const [status, setStatus] = useState<DictationStatus | null>(null);
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot>(EMPTY_WORKSPACE);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [vault, setVault] = useState<VaultStatus | null>(null);
  const [capabilities, setCapabilities] = useState<Capabilities>(EMPTY_CAPABILITIES);
  const [pendingControl, setPendingControl] = useState<PendingControlPlan | null>(null);
  const [autostart, setAutostart] = useState(false);

  const [geminiKeyDraft, setGeminiKeyDraft] = useState("");
  const [groqKeyDraft, setGroqKeyDraft] = useState("");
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

  const flashNotice = useCallback((msg: string) => {
    if (noticeTimerRef.current !== null) {
      window.clearTimeout(noticeTimerRef.current);
    }
    setUiNotice(msg);
    noticeTimerRef.current = window.setTimeout(() => {
      noticeTimerRef.current = null;
      setUiNotice((curr) => (curr === msg ? null : curr));
    }, 2600);
  }, []);

  useEffect(() => () => {
    if (noticeTimerRef.current !== null) {
      window.clearTimeout(noticeTimerRef.current);
    }
  }, []);

  const applyBootstrap = useCallback((payload: BootstrapPayload) => {
    lastCaptureIdRef.current = payload.workspace.history[0]?.id ?? null;
    lastSettingsRef.current = payload.settings;
    setData(payload);
    setStatus(payload.status);
    setWorkspace(payload.workspace);
    setSettings(payload.settings);
    setVault(payload.vault);
    setCapabilities(payload.capabilities ?? EMPTY_CAPABILITIES);
    setAutostart(payload.autostartEnabled);
  }, []);

  useEffect(() => {
    let active = true;
    const images = [slogan, petFaces, wordmark, decibeatLogo].map(src => {
      const img = new Image();
      img.src = src;
      return img.decode();
    });
    void Promise.allSettled([...images, document.fonts.ready]).then(() => {
      if (active) setAssetsReady(true);
    });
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
        if (!active) return;
        const newest = event.payload.history[0];
        const isNewCapture = newest !== undefined && newest.id !== lastCaptureIdRef.current;
        if (newest !== undefined) {
          lastCaptureIdRef.current = newest.id;
        }
        setWorkspace(event.payload);
        if (isNewCapture && newest.pasted) flashNotice("Yes! Pasted.");
      },
    );
    const unlistenNavigate = listen<string>("decibeat://navigate", (event) => {
      if (active && VALID_VIEWS.has(event.payload as ViewId)) {
        setView(event.payload as ViewId);
      }
    });
    const unlistenSettings = listen<AppSettings>("decibeat://settings", (event) => {
      if (!active) return;
      const prev = lastSettingsRef.current;
      lastSettingsRef.current = event.payload;
      setSettings(event.payload);
      if (prev && prev.activeMode !== event.payload.activeMode) {
        const modeLabel =
          event.payload.activeMode === "computer_use"
            ? "Control"
            : event.payload.activeMode === "action"
              ? "Action"
              : "Dictate";
        flashNotice(`Mode: ${modeLabel}`);
      } else if (!prev || prev.languageMode !== event.payload.languageMode) {
        const label =
          LANGUAGE_OPTIONS.find((opt) => opt.id === event.payload.languageMode)?.label ??
          event.payload.languageMode;
        flashNotice(`Language: ${label}`);
      }
    });
    const unlistenCapabilities = listen<Capabilities>("decibeat://capabilities", (event) => {
      if (active) setCapabilities(event.payload);
    });
    const unlistenPendingControl = listen<PendingControlPlan | null>(
      "decibeat://control-pending",
      (event) => {
        if (active) setPendingControl(event.payload);
      },
    );

    return () => {
      active = false;
      void unlistenStatus.then((fn) => fn());
      void unlistenWorkspace.then((fn) => fn());
      void unlistenNavigate.then((fn) => fn());
      void unlistenSettings.then((fn) => fn());
      void unlistenCapabilities.then((fn) => fn());
      void unlistenPendingControl.then((fn) => fn());
    };
  }, [applyBootstrap, flashNotice]);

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

  const persistSettings = useCallback(
    async (patch: Partial<AppSettings>, notice?: string) => {
      if (!settings) return;
      const next = { ...settings, ...patch };
      if (patch.primaryModel || patch.fallbackModel) setGeminiTest(null);
      if (patch.groqModel || patch.groqFallbackModel) setGroqTest(null);
      setUiError(null);
      setBusy("settings");
      try {
        const saved = await invoke<AppSettings>("save_settings", { settings: next });
        lastSettingsRef.current = saved;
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
        flashNotice(`Removed saved ${provider === "groq" ? "Groq" : "Gemini"} keys.`);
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

  const handleDeleteCapture = useCallback(async (id: number) => {
    setUiError(null);
    try {
      const snapshot = await invoke<WorkspaceSnapshot>("delete_capture", { id });
      setWorkspace(snapshot);
      setExpandedRawId((current) => current === id ? null : current);
      flashNotice("Dictation deleted.");
    } catch (err) {
      setUiError(formatError(err));
    }
  }, [flashNotice]);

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
      flashNotice("Macro added.");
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
      flashNotice("Tone added.");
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

  const handleSaveProfile = useCallback(
    async (profile: PersonalProfile) => {
      setUiError(null);
      setBusy("profile");
      try {
        const snap = await invoke<WorkspaceSnapshot>("save_profile", { profile });
        setWorkspace(snap);
        flashNotice(profile.shareWithAi ? "Personal context saved (enabled)." : "Personal context saved.");
      } catch (err) {
        setUiError(formatError(err));
      } finally {
        setBusy(null);
      }
    },
    [flashNotice],
  );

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
  const speechReady =
    Boolean(vault?.gemini.configured) ||
    (Boolean(settings?.groqEnabled) &&
      Boolean(vault?.groq.configured) &&
      Boolean(settings?.groqSttModel.trim()));
  const writer = settings?.writer;
  const anyReady = writer
    ? Boolean(vault?.[writer.provider]?.configured && (writer.useProviderAudio || speechReady))
    : speechReady;

  return (
    <div className="window-root">
      <TitleBar
        sidebarOpen={!!pinned}
        onToggleSidebar={toggleSidebar}
        onError={(msg) => setUiError(msg)}
      />
      <div className={view === "studio" ? "shell-scroll shell-scroll--desk" : "shell-scroll"}>
      <div
        className={pinned ? "app-shell app-shell--open" : "app-shell"}
      >
        <aside
          className={pinned ? "sidebar sidebar--open" : "sidebar sidebar--collapsed"}
          aria-label="Workspace navigation"
        >
        <div className="sidebar-top">
          <div className="brand">
            <span className="brand-mark" aria-hidden="true">
              <img src={decibeatLogo} alt="" width={34} height={34} className="brand-logo" />
              <svg viewBox="0 0 40 40" fill="none" className="brand-spark">
                <path d="M12 1q0 7 7 7-7 0-7 7 0-7-7-7 7 0 7-7Z" fill="var(--teal-bright)" />
                <path d="M31 24q0 5 5 5-5 0-5 5 0-5-5-5 5 0 5-5Z" fill="var(--aqua)" />
              </svg>
            </span>
            <img
              src={wordmark}
              srcSet={`${wordmark} 1x, ${wordmark2x} 2x, ${wordmark4x} 4x`}
              alt="Decibeat"
              className="brand-wordmark side-label-text"
            />
          </div>

          <nav className="side-nav" aria-label="Primary sections">
            {PRIMARY_NAV.map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                type="button"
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
                  aria-label={label}
                  data-tip={label}
                  aria-current={view === id ? "page" : undefined}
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

      <main className="workspace" ref={workspaceRef}>
        {(!data || !assetsReady) && !uiError ? (
          <div className="skeleton" role="status" aria-busy="true" aria-label="Loading Decibeat">
            <div><i /><i /><i /><i /></div><div><i /><i /><i /></div>
          </div>
        ) : <ViewStage key={view} transition={settings?.transitionStyle}>
        {data && !anyReady && view === "studio" && (
          <div className="callout callout--warn" role="status">
            <span className="callout-text">
              {writer && !vault?.[writer.provider]?.configured
                ? "Connect your writing service or switch back to Automatic."
                : vault?.groq.configured
                ? "Turn on Groq and choose Whisper under Model choices, or connect Gemini."
                : "Connect Gemini or Groq in Preferences to start dictating."}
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
                  Try again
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
          <div className="callout callout--ok toast" role="status">
            <span className="callout-text">
              <CheckIcon />
              {uiNotice}
            </span>
          </div>
        )}

        {data && view === "studio" && (
          <StudioView
            phase={phase}
            anyReady={anyReady}
            capabilities={capabilities}
            recordSeconds={recordSeconds}
            status={status}
            settings={settings}
            workspace={workspace}
            onPets={pets => setWorkspace(w => ({ ...w, pets }))}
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
            onDelete={handleDeleteCapture}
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

        {view === "shortcuts" && settings && (
          <ShortcutsView
            settings={settings}
            capabilities={capabilities}
            availableHotkeys={data?.availableHotkeys ?? []}
            busy={busy === "settings"}
            onPersistSettings={(patch, notice) => void persistSettings(patch, notice)}
          />
        )}

        {(view === "insights" || view === "scratchpad" || view === "transforms") && (
          <UpcomingView view={view} onBack={setView} />
        )}

        {view === "engine" && settings && (
          <EngineView
            data={data}
            onVaultChange={setVault}
            settings={settings}
            profile={workspace.profile ?? EMPTY_PROFILE}
            vault={vault}
            autostart={autostart}
            groqKeyDraft={groqKeyDraft}
            geminiKeyDraft={geminiKeyDraft}
            busy={busy}
            groqTest={groqTest}
            geminiTest={geminiTest}
            onGroqKeyChange={setGroqKeyDraft}
            onGeminiKeyChange={setGeminiKeyDraft}
            onPersistSettings={(patch, notice) => void persistSettings(patch, notice)}
            onSaveProfile={(profile) => void handleSaveProfile(profile)}
            onSaveKeys={(provider, raw) => void handleSaveKeys(provider, raw)}
            onClearKeys={(provider) => void handleClearKeys(provider)}
            onTest={(provider) => void handleTest(provider)}
            onToggleAutostart={() => void handleToggleAutostart()}
            onPurgeDismissed={() =>
              void invoke<WorkspaceSnapshot>("clear_history", { dismissedOnly: true })
                .then((snap) => {
                  setWorkspace(snap);
                  flashNotice("Deleted dismissed captures.");
                })
                .catch((e) => setUiError(formatError(e)))
            }
            onClearArchive={() =>
              void invoke<WorkspaceSnapshot>("clear_history", { dismissedOnly: false })
                .then((snap) => {
                  setWorkspace(snap);
                  flashNotice("Deleted all captures.");
                })
                .catch((e) => setUiError(formatError(e)))
            }
            onHideToTray={() =>
              void invoke("close_to_tray").catch((e) => setUiError(formatError(e)))
            }
            onQuit={() => void invoke("quit_app")}
          />
        )}
        </ViewStage>}
      </main>
      </div>
      </div>
      <Tooltip key={view} />
      {pendingControl && (
        <div className="confirm-backdrop" role="presentation">
          <div
            className="confirm-dialog"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="control-confirm-title"
          >
            <h2 id="control-confirm-title">Confirm desktop action</h2>
            <p className="confirm-sub">
              {pendingControl.executedCount > 0
                ? `${pendingControl.executedCount} safe step${pendingControl.executedCount === 1 ? "" : "s"} already ran. Review the next action before continuing:`
                : "Decibeat paused before running a sensitive system action:"}
            </p>
            <ul className="confirm-list">
              {pendingControl.stepLabels.map((label, idx) => (
                <li key={`${label}-${idx}`}>{label}</li>
              ))}
            </ul>
            <div className="actions-inline">
              <button
                type="button"
                className="btn"
                autoFocus
                onClick={() => void invoke("cancel_control_plan")}
              >
                Cancel
              </button>
              <button
                type="button"
                className="btn btn--danger"
                onClick={() => void invoke("confirm_control_plan")}
              >
                Run action
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
