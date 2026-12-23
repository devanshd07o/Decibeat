import { useCallback, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  MicIcon,
  GlobeIcon,
  LockIcon,
  BookOpenIcon,
  CheckIcon,
  CircleAlertIcon,
  ClockIcon,
  FileTextIcon,
  GridIcon,
  KeyboardIcon,
  ScissorsIcon,
  SettingsIcon,
  MonitorIcon,
  MessageIcon,
  UndoIcon,
  WandIcon,
} from "./components/Icons";
import { TitleBar } from "./components/TitleBar";
import { GeminiSetupGate } from "./components/GeminiSetupGate";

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
import { ActionView } from "./views/ActionView";
import { InfoView } from "./views/InfoView";
import { ArchiveView } from "./views/ArchiveView";
import { ControlView } from "./views/ControlView";
import { ControlMonitorScene } from "./components/ControlMonitorScene";
import { AccountDialog, AccountAvatar } from "./components/ControlAccount";
import { DictionaryView } from "./views/DictionaryView";
import { EngineView } from "./views/EngineView";
import { NotesView } from "./views/NotesView";
import { ShortcutsView } from "./views/ShortcutsView";
import { SnippetsView } from "./views/SnippetsView";
import { StudioView } from "./views/StudioView";
import { StylesView } from "./views/StylesView";
import { MODE_IDS, MODES, modeTip } from "./lib/modes";
import type {
  AppSettings,
  AppStyleProfile,
  AuthStatus,
  BootstrapPayload,
  Capabilities,
  ConnectionTestResult,
  DictationStatus,
  HistoryEntry,
  PendingControlPlan,
  PersonalProfile,
  VaultStatus,
  ViewId,
  VoiceMode,
  WorkspaceSnapshot,
} from "./types";

const MODE_ICONS = { dictate: MicIcon, action: WandIcon, computer_use: MonitorIcon, research: FileTextIcon };
const NAV = [
  { id: "studio", label: "Desk", icon: GridIcon },
  { id: "archive", label: "History", icon: ClockIcon },
  { id: "dictionary", label: "Dictionary", icon: BookOpenIcon },
  { id: "snippets", label: "Saved Phrases", icon: ScissorsIcon },
  { id: "styles", label: "Writing Style", icon: MessageIcon },
  { id: "shortcuts", label: "Shortcuts", icon: KeyboardIcon },
] as const;

const VALID_VIEWS = new Set<ViewId>([
  "studio", "action", "privacy", "terms", "website",
  "archive",
  "dictionary",
  "snippets",
  "styles",
  "control",
  "shortcuts",
  "scratchpad",
  "engine",
]);

export default function App() {
  const [view, setView] = useState<ViewId>(() => (window as Window & {__decibeatView?: ViewId}).__decibeatView ?? "studio");
  const [pinned, setPinned] = useState<boolean>(() => !window.matchMedia("(max-width: 820px)").matches);
  useEffect(() => {
    const narrow = window.matchMedia("(max-width: 820px)");
    let widePreference = false;
    const resize = () => {
      if (narrow.matches) {
        widePreference = document.querySelector(".sidebar--open") !== null;
        setPinned(false);
      } else setPinned(widePreference);
    };
    narrow.addEventListener("change", resize);
    return () => narrow.removeEventListener("change", resize);
  }, []);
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
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && pinned && window.matchMedia("(max-width: 820px)").matches) {
        e.preventDefault();
        setPinned(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pinned]);

  const closeDrawerOnNarrow = useCallback(() => {
    if (window.matchMedia("(max-width: 820px)").matches) {
      setPinned(false);
    }
  }, []);

  useEffect(() => {
    workspaceRef.current?.closest(".shell-scroll")?.scrollTo({top:0,behavior:"instant"});
  }, [view]);

  const [assetsReady, setAssetsReady] = useState(false);
  const [data, setData] = useState<BootstrapPayload | null>(null);
  const [status, setStatus] = useState<DictationStatus | null>(null);
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot>(EMPTY_WORKSPACE);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [vault, setVault] = useState<VaultStatus | null>(null);
  const [capabilities, setCapabilities] = useState<Capabilities>(EMPTY_CAPABILITIES);
  const [pendingControl, setPendingControl] = useState<PendingControlPlan | null>(null);
  const [auth, setAuth] = useState<AuthStatus>({
    email: "",
    signedIn: false,
    displayName: "",
  });
  const [authModalOpen, setAuthModalOpen] = useState(false);
  const [toolsOpen, setToolsOpen] = useState(false);
  const [linksOpen, setLinksOpen] = useState(false);
  const [authBusy, setAuthBusy] = useState(false);
  const loginAttempt = useRef(0);
  const previousView = useRef<ViewId>("studio");
  useEffect(() => {
    if (view !== "control") previousView.current = view;
  }, [view]);

  const [authError, setAuthError] = useState<string | null>(null);
  const [autostart, setAutostart] = useState(false);
  const shownRef = useRef(false);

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
  const [shortcutIssues, setShortcutIssues] = useState<string[]>([]);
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

  useEffect(() => {
    if (shownRef.current || (!((data && assetsReady) || uiError))) return;
    shownRef.current = true;
    const raf1 = window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => {
        void invoke("show_main_window").catch(() => {});
      });
    });
    return () => window.cancelAnimationFrame(raf1);
  }, [data, assetsReady, uiError]);

  const applyBootstrap = useCallback((payload: BootstrapPayload) => {
    lastCaptureIdRef.current = payload.workspace.history[0]?.id ?? null;
    lastSettingsRef.current = payload.settings;
    setData(payload);
    setShortcutIssues(payload.hotkeyConflicts ?? []);
    setStatus(payload.status);
    setWorkspace(payload.workspace);
    setSettings(payload.settings);
    setVault(payload.vault);
    setCapabilities(payload.capabilities ?? EMPTY_CAPABILITIES);
    if (payload.auth) {
      setAuth(payload.auth);

    }
    setView(current => !payload.vault.gemini.configured ? "studio" : current);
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
        setView(event.payload === "studio" && lastSettingsRef.current
          ? MODES[lastSettingsRef.current.activeMode].view : event.payload as ViewId);
      }
    });
    const unlistenSettings = listen<AppSettings>("decibeat://settings", (event) => {
      if (!active) return;
      const prev = lastSettingsRef.current;
      lastSettingsRef.current = event.payload;
      setSettings(event.payload);
      if (prev && prev.activeMode !== event.payload.activeMode) {
        const modeLabel = MODES[event.payload.activeMode].label;
        setView(current => MODE_IDS.some(id => MODES[id].view === current)
          ? MODES[event.payload.activeMode].view : current);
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
    const unlistenAuth = listen<AuthStatus>("decibeat://auth", (event) => {
      if (active) {
        setAuth(event.payload);
        if (!event.payload.signedIn) setAuthModalOpen(false);
      }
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
      void unlistenAuth.then((fn) => fn());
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
      if (!settings) return false;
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
        return true;
      } catch (err) {
        setUiError(formatError(err));
        return false;
      } finally {
        if (Object.keys(patch).some(field => field.toLowerCase().endsWith("hotkey"))) {
          void invoke<string[]>("get_hotkey_conflicts").then(setShortcutIssues).catch(() => {});
        }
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
        flashNotice(updated[provider].source === "env"
          ? `Saved key removed. Still using ${provider.toUpperCase()}_API_KEY.`
          : `Removed saved ${provider === "groq" ? "Groq" : "Gemini"} keys.`);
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
      flashNotice("Entry deleted.");
    } catch (err) {
      setUiError(formatError(err));
    }
  }, [flashNotice]);

  const historyProps = {
    history: workspace.history, copiedId, expandedRawId,
    onDelete: handleDeleteCapture, onCopy: handleCopy, onToggleDismiss: handleToggleDismiss,
    onToggleRaw: (id: number) => setExpandedRawId(curr => curr === id ? null : id),
  };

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
    window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
    flashNotice(`Download requested for ${active.length} ${active.length === 1 ? 'entry' : 'entries'}.`);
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
      flashNotice("Phrase saved.");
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
      flashNotice("Writing style added.");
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

  const handleUpdateStyle = useCallback(async (st: AppStyleProfile) => {
    setUiError(null);
    try {
      const snap = await invoke<WorkspaceSnapshot>("upsert_style", {
        id: st.id,
        name: st.name,
        appKeywords: st.appKeywords,
        instruction: st.instruction,
        enabled: st.enabled,
      });
      setWorkspace(snap);
      flashNotice("Writing style updated.");
    } catch (err) {
      setUiError(formatError(err));
    }
  }, [flashNotice]);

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
  const geminiReady = Boolean(vault?.gemini.configured);
  const writer = settings?.writer;
  const anyReady = geminiReady && (!writer || !!vault?.[writer.provider]?.configured);

  const switchingBlocked = !settings || busy === "settings" || phase === "recording" || phase === "refining";
  const openAuth = () => setAuthModalOpen(true);
  const cancelLogin = useCallback(() => {
    loginAttempt.current++;
    setAuthError(null);
    setAuthBusy(false);
    void invoke<AuthStatus>("auth_sign_out").then(setAuth).catch(err => setUiError(formatError(err)));
  }, []);
  const leaveControl = useCallback(() => {
    if (authBusy) cancelLogin();
    setAuthError(null);
    setView(previousView.current);
  }, [authBusy, cancelLogin]);
  useEffect(() => {
    if (view !== "control" && authBusy && !auth.signedIn) cancelLogin();
    if (view !== "control") setAuthError(null);
    if (view !== "control" || auth.signedIn) return;
    const escape = (e: KeyboardEvent) => { if (!e.defaultPrevented && e.key === "Escape") leaveControl(); };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [view, authBusy, auth.signedIn, cancelLogin, leaveControl]);
  const googleLogin = async () => {
    if (authBusy) return;
    const attempt = ++loginAttempt.current;
    setAuthBusy(true);
    setAuthError(null);
    try {
      const result = await invoke<AuthStatus>("auth_sign_in");
      if (attempt !== loginAttempt.current) return;
      setAuth(result);
      // Authentication unlocks Control. Only explicit mode selection changes the hotkey.
    } catch (err) {
      if (attempt === loginAttempt.current) setAuthError(formatError(err));
    } finally {
      if (attempt === loginAttempt.current) setAuthBusy(false);
    }
  };
  const readyFor = (mode: VoiceMode) => ({
    dictate: anyReady, action: capabilities.actionModeReady,
    research: capabilities.noteAiReady, computer_use: capabilities.computerUseReady,
  })[mode];
  const selectMode = async (mode: VoiceMode) => {
    if (!settings || (switchingBlocked && settings.activeMode !== mode)) return;
    if (mode !== "dictate" && !readyFor(mode)) {
      setView(MODES[mode].view);
      return;
    }
    if (settings.activeMode === mode || await persistSettings({activeMode:mode})) setView(MODES[mode].view);
  };
  const toggleVoice = () => void invoke("toggle_dictation").catch(e => setUiError(formatError(e)));
  const cancelVoice = () => void invoke("cancel_dictation").catch(e => setUiError(formatError(e)));
  function voiceControls(mode: "action" | "computer_use" | "research") {
    if (!settings) return null;
    const ready = readyFor(mode);
    const current = settings.activeMode === mode;
    const recording = current && phase === "recording";
    const [start, stop] = {
      action: ["Speak request", "Generate"],
      computer_use: ["Speak command", "Run command"],
      research: ["Record note", "Stop & save"],
    }[mode];
    return <div className="mode-controls">
      <div className="actions-inline">
        {recording && <button className="btn" onClick={cancelVoice}>Cancel</button>}
        <button className="btn btn--primary" disabled={switchingBlocked && !recording}
          onClick={() => !ready ? setView("engine") : !current ? void selectMode(mode) : toggleVoice()}>
          <MicIcon />{!ready ? "Set up voice" : !current ? "Use " + MODES[mode].label
            : recording ? stop : phase === "refining" ? "Working…" : start}
        </button>
      </div>
      <span className="meta-line">{recording ? "Listening · " + recordSeconds + "s"
        : current && ready ? `${settings.hotkey} records ${MODES[mode].label} (works in background)` : `Active mode: ${MODES[settings.activeMode].label} · ${settings.hotkey}`}</span>
    </div>;
  }

  const navItem = ({ id, label, icon: Icon }: typeof NAV[number]) => (
    <button key={id} type="button" aria-label={label} data-tip={label}
      className={view === id ? "side-btn side-btn--active" : "side-btn"}
      aria-current={view === id ? "page" : undefined}
      disabled={id === "studio" && switchingBlocked && settings?.activeMode !== "dictate"}
      onClick={() => {
        if (id === "studio") void selectMode("dictate");
        else setView(id);
        closeDrawerOnNarrow();
      }}>
      <span className="side-ico"><Icon /></span>
      <span className="side-label-text">{label}</span>
      {id === "studio" && settings?.activeMode === "dictate" && <span className="side-label-text mode-status">Dictate</span>}
    </button>
  );

  const [enteredDesk, setEnteredDesk] = useState(false);
  const showSetupGate = data && assetsReady && !geminiReady && !settings?.onboardingCompleted && !enteredDesk;
  const enterDesk = (updated?: VaultStatus, message?: string) => {
    setEnteredDesk(true);
    setView("studio");
    setUiError(null);
    if (updated) setVault(updated);
    if (message) flashNotice(message);
    if (settings && (!settings.onboardingCompleted || settings.activeMode !== "dictate")) {
      void persistSettings({ onboardingCompleted: true, activeMode: "dictate" });
    }
  };

  if (showSetupGate) {
    return (
      <div className="window-root">
        <TitleBar
          sidebarOpen={false}
          showSidebarToggle={false}
          onToggleSidebar={toggleSidebar}
          onError={(msg) => setUiError(msg)}
        />
        <GeminiSetupGate
          hotkey={settings?.hotkey ?? "Ctrl+Alt+Space"}
          onExplore={() => enterDesk()}
          onComplete={enterDesk}
        />
      </div>
    );
  }

  return (
    <div className="window-root">
      <TitleBar
        account={auth.signedIn ? (
          <button type="button" className="tb-account" onClick={openAuth}
            aria-label="Google account and sign out" title="Google account and sign out">
            <AccountAvatar account={auth} />
            <bdi>{auth.displayName || auth.email}</bdi>
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.8" aria-hidden="true"><path d="m4 6 4 4 4-4"/></svg>
          </button>
        ) : null}
        sidebarOpen={!!pinned}
        onToggleSidebar={toggleSidebar}
        onError={(msg) => setUiError(msg)}
      />
      {data && assetsReady && !geminiReady && view !== "privacy" && view !== "terms" &&
        <GeminiSetupGate compact hotkey={settings?.hotkey ?? ""} onExplore={() => setView("privacy")} onComplete={enterDesk} />}
      {data && !geminiReady && (view === "privacy" || view === "terms") &&
        <button type="button" className="btn-link" onClick={() => setView("studio")}>← Back to Desk</button>}
      <div inert={!!data && !geminiReady && view !== "privacy" && view !== "terms"} className={view === "studio" ? "shell-scroll shell-scroll--desk" : "shell-scroll"}>
      <div
        className={pinned ? "app-shell app-shell--open" : "app-shell"}
      >
        <div className={pinned ? "drawer-backdrop drawer-backdrop--open" : "drawer-backdrop"} aria-hidden="true" onClick={() => setPinned(false)} />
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

          <nav className="side-nav" aria-label="Workspace">
            {NAV.slice(0, 2).map(navItem)}
          </nav>
          <div className="side-group">
            <span aria-hidden="true" className="side-label side-label-text">Voice modes</span>
            <nav className="side-nav side-modes" aria-label="Voice modes">
              {MODE_IDS.filter(id => id !== "dictate").map((mode) => {
                const { label } = MODES[mode];
                const Icon = MODE_ICONS[mode];
                const locked = mode === "computer_use" && !auth.signedIn;
                const active = settings?.activeMode === mode && !locked;
                return (
                  <button key={mode} type="button" aria-current={view === MODES[mode].view ? "page" : undefined}
                    aria-label={label}
                    aria-description={locked ? "Sign in to unlock Control" : undefined}
                    data-tip={modeTip(mode, settings, capabilities)}
                    disabled={switchingBlocked && !active}
                    className={view === MODES[mode].view ? "side-btn side-btn--active" : "side-btn"}
                    onClick={() => { void selectMode(mode); closeDrawerOnNarrow(); }}>
                    <span className="side-ico">{locked ? <LockIcon /> : <Icon />}</span>
                    <span className="side-label-text">{label}</span>
                    {(active || locked) && <span className="side-label-text mode-status">{locked ? "Locked" : "Active"}</span>}
                  </button>
                );
              })}
            </nav>
          </div>
          <div className="side-group side-tools">
            <button type="button" className="side-btn compact-tools" aria-expanded={toolsOpen}
              onClick={() => setToolsOpen(!toolsOpen)}>
              <GridIcon /> Tools {toolsOpen ? "−" : "+"}
            </button>
            <span aria-hidden="true" className="side-label side-label-text">Tools</span>
            <nav className="side-nav" aria-label="Tools" data-expanded={toolsOpen}>{NAV.slice(2).map(navItem)}</nav>
          </div>
          <div className="side-group side-resources">
            <span aria-hidden="true" className="side-label side-label-text">Help &amp; Site</span>
            <nav className="side-nav" aria-label="Help and website">
              <button className={view === "website" ? "side-btn side-btn--active" : "side-btn"}
                aria-label="Help and reports" data-tip="Help and reports"
                onClick={() => { setView("website"); closeDrawerOnNarrow(); }}>
                <span className="side-ico"><GlobeIcon /></span>
                <span className="side-label-text">Help &amp; reports</span>
              </button>
            </nav>
            <nav className="side-nav" aria-label="Legal">
              <button className="side-btn" type="button" aria-expanded={linksOpen} aria-label="Privacy & Terms"
                data-tip="Privacy & Terms" onClick={e => {
                  const nav = e.currentTarget.parentElement;
                  if (!linksOpen) requestAnimationFrame(() => nav?.scrollIntoView({block:"nearest"}));
                  setLinksOpen(!linksOpen);
                }}>
                <span className="side-ico"><FileTextIcon /></span>
                <span className="side-label-text">Privacy &amp; Terms</span>
                <span className="side-label-text mode-status">{linksOpen ? "−" : "+"}</span>
              </button>
              {linksOpen && ([
                ["privacy", "Privacy Policy", FileTextIcon],
                ["terms", "Terms of Service", FileTextIcon],
              ] as const).map(([id, label, Icon]) =>
                <button key={id} className={view === id ? "side-btn side-btn--active" : "side-btn"}
                  aria-label={label} data-tip={label} onClick={() => { setView(id); closeDrawerOnNarrow(); }}>
                  <span className="side-ico"><Icon /></span><span className="side-label-text">{label}</span>
                </button>)}
            </nav>
          </div>
        </div>

        <div className="sidebar-bottom">
          <div className="side-rule" aria-hidden="true" />
          <button
            type="button"
            aria-label="Settings"
            data-tip="Settings"
            className={view === "engine" ? "side-btn side-btn--active" : "side-btn"}
            aria-current={view === "engine" ? "page" : undefined}
            onClick={() => { setView("engine"); closeDrawerOnNarrow(); }}
          >
            <span className="side-ico"><SettingsIcon /></span>
            <span className="side-label-text">Settings</span>
          </button>
        </div>
      </aside>

      <main className="workspace" ref={workspaceRef}>
        {(!data || !assetsReady) && !uiError ? (
          <div className="skeleton" role="status" aria-busy="true" aria-label="Loading Decibeat">
            <div><i /><i /><i /><i /></div><div><i /><i /><i /></div>
          </div>
        ) : <ViewStage key={view} transition={settings?.transitionStyle}>
        {data && geminiReady && !anyReady && view === "studio" && (
          <div className="callout callout--warn" role="status">
            <span className="callout-text">
              {writer && !vault?.[writer.provider]?.configured
                ? "Connect your writing service or switch back to Automatic."
                : vault?.groq.configured
                ? "Turn on Groq and choose Whisper under Model choices, or connect Gemini."
                : "Connect Gemini or Groq in Settings to start dictating."}
            </span>
            <button
              type="button"
              className="btn btn--primary"
              onClick={() => setView("engine")}
            >
              Open Settings
            </button>
            <button
              type="button"
              className="btn-link"
              onClick={() => setView("privacy")}
            >
              Privacy summary
            </button>
          </div>
        )}

        {shortcutIssues.length > 0 && (
          <div className="callout callout--error" role="alert">
            <span className="callout-text">Windows couldn’t register {shortcutIssues.join(", ")}. Choose another shortcut or use the mic button.</span>
            {view !== "shortcuts" && <button type="button" className="btn-link" onClick={() => setView("shortcuts")}>Change shortcuts</button>}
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
            recordSeconds={recordSeconds}
            status={status}
            settings={settings}
            workspace={workspace}
            onPets={pets => setWorkspace(w => ({ ...w, pets }))}
            busy={busy}
            copiedId={copiedId}
            expandedRawId={expandedRawId}
            onToggleDictation={toggleVoice}
            onCancelDictation={cancelVoice}
            onPersistSettings={(patch, notice) => void persistSettings(patch, notice)}
            onOpenView={setView}
            onSearchJump={setArchiveSearch}
            onToggleStyle={(st) => void handleToggleStyle(st)}
            onSaveProfile={handleSaveProfile}
            onCopy={(entry) => void handleCopy(entry)}
            onToggleRaw={(id) =>
              setExpandedRawId((curr) => (curr === id ? null : id))
            }
            onToggleDismiss={(entry) => void handleToggleDismiss(entry)}
          />
        )}

        {view === "archive" && (
          <ArchiveView
            {...historyProps}
            search={archiveSearch}
            lang={archiveLang}
            onSearchChange={setArchiveSearch}
            onLangChange={setArchiveLang}
            onExport={handleExport}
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
            onUpdate={handleUpdateStyle}
            onDelete={(id) =>
              void invoke<WorkspaceSnapshot>("delete_style", { id })
                .then(setWorkspace)
                .catch((e) => setUiError(formatError(e)))
            }
          />
        )}

        {(view === "website" || view === "privacy" || view === "terms") && (
          <InfoView
            page={view}
            version={data?.version ?? "0.5.8"}
            settings={settings}
            vault={vault}
            onOpenPage={setView}
          />
        )}

        {view === "action" && settings && (
          <ActionView settings={settings} busy={busy} voice={voiceControls("action")}
            historyProps={historyProps}
            profile={workspace.profile ?? EMPTY_PROFILE} onSaveProfile={handleSaveProfile}
            onPersistSettings={persistSettings} />
        )}

        {view === "control" && !auth.signedIn && (
          <section className="control-entry" aria-labelledby="control-title">
            <button type="button" className="control-back" onClick={leaveControl}>← Back</button>
            <div className="control-intro">
              <span className="control-label"><LockIcon /> Computer Control</span>
              <h1 id="control-title">Control your PC <em>by voice.</em></h1>
              <p>Open apps, find files and switch windows. Sign in with Google to unlock Control until you quit Decibeat.</p>
              <div className="control-example">
                <MicIcon /><span>Try saying <strong>“Open Calculator”</strong></span>
              </div>
              <button type="button" className="google-access" disabled={authBusy} onClick={googleLogin}>
                <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
                  <path fill="#4285F4" d="M23 12.3c0-.8-.07-1.56-.2-2.3H12v4.4h6.15a5.3 5.3 0 0 1-2.28 3.47v2.87h3.7C21.74 18.73 23 15.8 23 12.3Z"/>
                  <path fill="#34A853" d="M12 23.5c3.1 0 5.7-1.03 7.57-2.76l-3.7-2.87A6.96 6.96 0 0 1 5.5 14.2H1.67v2.94A11.44 11.44 0 0 0 12 23.5Z"/>
                  <path fill="#FBBC05" d="M5.5 14.2a6.97 6.97 0 0 1 0-4.4V6.86H1.67a11.55 11.55 0 0 0 0 10.28Z"/>
                  <path fill="#EA4335" d="M12 5.06a6.3 6.3 0 0 1 4.46 1.75l3.31-3.3A11.4 11.4 0 0 0 1.67 6.86L5.5 9.8A6.91 6.91 0 0 1 12 5.06Z"/>
                </svg>
                {authBusy ? "Waiting for Google…" : "Continue with Google"}
              </button>
              {authBusy && (
                <div role="status" className="control-wait">
                  <span className="control-wait-dot" aria-hidden="true" />
                  <div className="control-wait-copy">
                    <strong>Continue in your browser.</strong>
                    <span>Decibeat will switch back automatically when Google confirms. Didn’t switch? Return to this window after approving.</span>
                  </div>
                  <button type="button" className="control-wait-cancel" onClick={cancelLogin}>Cancel</button>
                </div>
              )}
              {authError && (
                <div className="control-err" role="alert">
                  <CircleAlertIcon />
                  <span>{authError}</span>
                </div>
              )}
              <div className="control-disclosure">
                Google shares your name and verified email. No inbox access.
                Control sends commands and relevant app, window or file details to your AI provider.{" "}
                <button type="button" onClick={() => setView("privacy")}>Privacy policy</button>
              </div>
            </div>
            <div className="control-illustration" aria-hidden="true">
              <ControlMonitorScene waiting={authBusy} />
            </div>
          </section>
        )}
        {view === "control" && auth.signedIn && (
          <ControlView
            customApps={workspace.customApps ?? []}
            controlLog={workspace.controlLog ?? []}
            voice={voiceControls("computer_use")}
            account={auth}
            onAccount={openAuth}
            busy={busy === "control"}
            onAddApp={async (name, alias, target, category) => {
              setBusy("control");
              setUiError(null);
              try {
                setWorkspace(await invoke<WorkspaceSnapshot>("add_custom_app", {name,alias,target,category}));
                flashNotice("Saved. Say “Open " + (alias || name) + "”.");
                return true;
              } catch (e) {
                setUiError(formatError(e));
                return false;
              } finally { setBusy(null); }
            }}
            onDeleteApp={(id) =>
              void invoke<WorkspaceSnapshot>("delete_custom_app", { id })
                .then(setWorkspace)
                .catch((e) => setUiError(formatError(e)))
            }
            onLaunchApp={(id) =>
              void invoke<string>("launch_custom_app", { id })
                .then((msg) => flashNotice(msg))
                .catch((e) => setUiError(formatError(e)))
            }
          />
        )}

        {view === "scratchpad" && (
          <NotesView
            notes={workspace.notes ?? []}
            voice={voiceControls("research")}
            busy={!settings || busy === "notes" || busy === "settings"}
            enhanceNotes={!!settings?.notesEnhance}
            onToggleEnhance={(next) =>
              void persistSettings(
                { notesEnhance: next },
                next
                  ? "Quick Notes will save enhanced notes."
                  : "Quick Notes will save your exact words.",
              )
            }
            onSaveNote={async (id, title, body, tags, pinned) => {
              setBusy("notes");
              setUiError(null);
              try {
                const snap = await invoke<WorkspaceSnapshot>("upsert_note", { id, title, body, tags, pinned });
                setWorkspace(snap);
                flashNotice(id ? "Note updated." : "Note saved.");
                return true;
              } catch (e) {
                setUiError(formatError(e));
                return false;
              } finally {
                setBusy(null);
              }
            }}
            onTogglePin={(id) =>
              void invoke<WorkspaceSnapshot>("toggle_note_pin", { id })
                .then(setWorkspace)
                .catch((e) => setUiError(formatError(e)))
            }
            onDeleteNote={(id) =>
              void invoke<WorkspaceSnapshot>("delete_note", { id })
                .then(setWorkspace)
                .catch((e) => setUiError(formatError(e)))
            }
            onCopy={(text) =>
              void navigator.clipboard
                ?.writeText(text)
                .then(() => flashNotice("Copied note."))
                .catch(() => {})
            }
          />
        )}

        {view === "shortcuts" && settings && (
          <ShortcutsView
            settings={settings}
            availableHotkeys={data?.availableHotkeys ?? []}
            busy={busy === "settings"}
            onPersistSettings={(patch, notice) => void persistSettings(patch, notice)}
          />
        )}

        {view === "engine" && settings && (
          <EngineView
            data={data}
            onVaultChange={(next) => {
              setVault(next);
              setGeminiTest(null);
              setGroqTest(null);
            }}
            settings={settings}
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
            onSaveKeys={(provider, raw) => void handleSaveKeys(provider, raw)}
            onClearKeys={(provider) => void handleClearKeys(provider)}
            onTest={(provider) => void handleTest(provider)}
            onToggleAutostart={() => void handleToggleAutostart()}
            onPurgeDismissed={() =>
              void invoke<WorkspaceSnapshot>("clear_history", { dismissedOnly: true })
                .then((snap) => {
                  setWorkspace(snap);
                  flashNotice("Removed hidden entries.");
                })
                .catch((e) => setUiError(formatError(e)))
            }
            onClearArchive={() =>
              void invoke<WorkspaceSnapshot>("clear_history", { dismissedOnly: false })
                .then((snap) => {
                  setWorkspace(snap);
                  flashNotice("History cleared.");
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
      {authModalOpen && auth.signedIn && (
        <AccountDialog account={auth} onClose={() => setAuthModalOpen(false)} onSignOut={async () => {
          loginAttempt.current++;
          const result = await invoke<AuthStatus>("auth_sign_out");
          if (result.signedIn) throw new Error("Control is still signed in.");
          setAuth(result);
          setAuthModalOpen(false);
          setPendingControl(null);
          setAuthBusy(false);
          setAuthError(null);
          if (view === "control") workspaceRef.current?.closest(".shell-scroll")?.scrollTo(0, 0);
          flashNotice("Signed out. Control is locked.");
        }} />
      )}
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
