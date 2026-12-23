import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { MinimizeIcon, PowerIcon } from "../components/Icons";
import { Switch } from "../components/Switch";
import { ModelPicker } from "../components/ModelPicker";
import { modelLabel } from "../lib/format";
import { MODES } from "../lib/modes";
import type {
  AppSettings,
  BootstrapPayload,
  ConnectionTestResult,
  TransitionStyle,
  VaultStatus,
} from "../types";

export function EngineView({
  data,
  onVaultChange,
  settings,
  vault,
  autostart,
  groqKeyDraft,
  geminiKeyDraft,
  busy,
  groqTest,
  geminiTest,
  onGroqKeyChange,
  onGeminiKeyChange,
  onPersistSettings,
  onSaveKeys,
  onClearKeys,
  onTest,
  onToggleAutostart,
  onPurgeDismissed,
  onClearArchive,
  onHideToTray,
  onQuit,
}: {
  data: BootstrapPayload | null;
  onVaultChange: (vault: VaultStatus) => void;
  settings: AppSettings;
  vault: VaultStatus | null;
  autostart: boolean;
  groqKeyDraft: string;
  geminiKeyDraft: string;
  busy: string | null;
  groqTest: ConnectionTestResult | null;
  geminiTest: ConnectionTestResult | null;
  onGroqKeyChange: (val: string) => void;
  onGeminiKeyChange: (val: string) => void;
  onPersistSettings: (patch: Partial<AppSettings>, notice?: string) => void;
  onSaveKeys: (provider: "gemini" | "groq", raw: string) => void;
  onClearKeys: (provider: "gemini" | "groq") => void;
  onTest: (provider: "gemini" | "groq") => void;
  onToggleAutostart: () => void;
  onPurgeDismissed: () => void;
  onClearArchive: () => void;
  onHideToTray: () => void;
  onQuit: () => void;
}) {
  const [removing, setRemoving] = useState<"gemini" | "groq" | null>(null);
  const [refresh, setRefresh] = useState("");
  const [tab, setTab] = useState("Voice services");
  const [clear, setClear] = useState<"hidden" | "all" | null>(null);

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Settings</h1>
          <p className="view-sub">Voice services, shortcuts, floating mic, and saved data.</p>
        </div>
      </div>

      <nav className="settings-nav" aria-label="Settings sections">
        {["Voice services", "General", "Floating mic", "History", "App"].map((label) => (
          <button
            type="button"
            key={label}
            aria-pressed={tab === label}
            onClick={() => {
              setTab(label);
              setClear(null);
              setRemoving(null);
            }}
          >
            {label}
          </button>
        ))}
      </nav>

      {tab === "Voice services" && (
        <div className="settings-stack">
          <div className="provider-meta-row">
            <h2 className="settings-heading">API keys</h2>
            <button type="button" className="btn" disabled={busy !== null || refresh === "Checking…"}
              onClick={async () => {
                setRemoving(null);
                setRefresh("Checking…");
                try {
                  onVaultChange(await invoke<VaultStatus>("get_key_status"));
                  setRefresh("Key status refreshed");
                } catch { setRefresh("Couldn’t read key status. Restart Decibeat and try again."); }
              }}>Refresh key status</button>
            {refresh && <span role="status" className="meta-line">{refresh}</span>}
          </div>
          <section className="active-routing" aria-label="Active voice routing">
            <div className="active-routing-item">
              <span className="active-routing-label">Speech to text</span>
              <strong className="active-routing-val">
                {settings.writer?.useProviderAudio
                  ? "Custom writer"
                  : settings.groqEnabled && vault?.groq.configured && settings.groqSttModel
                    ? `Groq · ${modelLabel(settings.groqSttModel)}`
                    : vault?.gemini.configured
                      ? `Gemini · ${modelLabel(settings.primaryModel)}`
                      : "Not connected"}
              </strong>
            </div>
            <div className="active-routing-item">
              <span className="active-routing-label">Cleanup &amp; AI Action</span>
              <strong className="active-routing-val">
                {settings.writer && vault?.[settings.writer.provider]?.configured
                  ? `Custom writer (${settings.writer.provider})`
                  : settings.groqEnabled && vault?.groq.configured
                    ? `Groq · ${modelLabel(settings.groqModel)}`
                    : vault?.gemini.configured
                      ? `Gemini · ${modelLabel(settings.primaryModel)}`
                      : "Not connected"}
              </strong>
            </div>
          </section>

          <div className="settings-list">
            <p className="meta-line">Speech recognition sends recordings to the selected provider. Cleanup and AI Action send text to the writing provider. Groq is optional. Each provider sets its own limits and may charge for requests.</p>
            {(["gemini", "groq"] as const).map((provider) => {
              const gemini = provider === "gemini";
              const name = gemini ? "Gemini" : "Groq";
              const key = vault?.[provider];
              const envName = gemini ? "GEMINI_API_KEY" : "GROQ_API_KEY";
              const draft = gemini ? geminiKeyDraft : groqKeyDraft;
              const result = gemini ? geminiTest : groqTest;
              const models = (gemini ? data?.availableGeminiModels : data?.availableGroqModels) ?? [];
              const main = gemini ? settings.primaryModel : settings.groqModel;
              const backup = gemini ? settings.fallbackModel : settings.groqFallbackModel;
              const usingWhisper = settings.groqEnabled && vault?.groq.configured && settings.groqSttModel;

              return (
                <section className="settings-section" key={provider}>
                  <div className="provider-head-row">
                    <div className="toggle-copy">
                      <h2 className="settings-heading">{name}</h2>
                      <p className="meta-line">
                        {settings.writer?.useProviderAudio
                          ? "Available when you switch back to usual speech settings."
                          : gemini
                            ? usingWhisper
                              ? "Fallback speech recognition when Groq is unavailable."
                              : "Primary speech-to-text and default cleanup."
                            : settings.writer
                              ? "Optional Whisper speech recognition or text cleanup."
                              : "Optional faster cleanup and Whisper speech recognition."}
                      </p>
                    </div>
                    <div className="provider-head-actions">
                      {!gemini && (
                        <div className="style-toggle-wrap">
                          <span className="meta-line">{settings.groqEnabled ? "On" : "Off"}</span>
                          <Switch
                            checked={settings.groqEnabled}
                            disabled={busy !== null}
                            label="Use Groq"
                            onToggle={() => onPersistSettings({ groqEnabled: !settings.groqEnabled })}
                          />
                        </div>
                      )}
                      {key?.configured && (
                        <button
                          type="button"
                          className="btn"
                          disabled={busy !== null}
                          aria-label={`Test ${name} connection`}
                          onClick={() => onTest(provider)}
                        >
                          {busy === `test-${provider}` ? "Checking…" : "Test connection"}
                        </button>
                      )}
                    </div>
                  </div>

                  <div className="provider-meta-row">
                    <span className="meta-line">
                      {key?.source === "unavailable"
                        ? "Windows Credential Manager is unavailable. Unlock Windows and reopen Decibeat."
                        : key?.configured
                          ? key.source === "env"
                            ? `${key.keyCount} from the Windows environment · No key saved in Decibeat`
                            : `${key.keyCount} ${name} ${key.keyCount === 1 ? "key" : "keys"} saved in Windows Credential Manager · Hidden for privacy`
                          : "No key saved."}
                    </span>
                    {key?.source === "vault" && (
                      <button type="button" className="btn-link btn-link--danger"
                        disabled={busy !== null} onClick={() => setRemoving(provider)}>
                        {key.keyCount > 1 ? `Remove all ${name} keys` : `Remove ${name} key`}
                      </button>
                    )}
                    {result && result.model === main && refresh !== "Checking…" && (
                      <span role="status" className={`meta-line ${result.ok ? "meta-ok" : ""}`}>
                        {result.message}
                      </span>
                    )}
                  </div>

                  {key?.source === "vault" && (
                    <p className="meta-line">Windows Credentials · Decibeat/{name}ApiKeys
                      {key.environmentFallback && <> · Removing the saved key will switch to <strong>{envName}</strong>.</>}
                    </p>
                  )}
                  {key?.source === "env" && (
                    <p className="meta-line">Using <strong>{envName}</strong>. Manage it in Windows Environment Variables, then quit and reopen Decibeat.</p>
                  )}
                  {key?.source === "vault" && removing === provider && (
                    <div className="form-stack" role="group" aria-label={`Confirm removal of ${name} keys`}>
                      <p>Remove {key.keyCount} saved {name} {key.keyCount === 1 ? "key" : "keys"} from this PC? This won’t revoke provider access.
                        {key.environmentFallback ? ` Decibeat will still use ${envName}.` : gemini ? " You’ll need a Gemini key to continue." : ""}
                      </p>
                      <div className="actions-inline">
                        <button type="button" className="btn" onClick={() => setRemoving(null)}>Cancel</button>
                        <button type="button" className="btn btn-link--danger" disabled={busy !== null}
                          onClick={() => { setRemoving(null); onClearKeys(provider); }}>Confirm removal</button>
                      </div>
                    </div>
                  )}
                  <div className="provider-details-row">
                    <details className="preferences-options" key={key?.source} open={!key?.configured}>
                      <summary className="key-management">{key?.source === "vault" ? `Manage ${name} ${key.keyCount === 1 ? "key" : "keys"}` : `Add ${name} key`}</summary>
                      <div className="form-stack">
                        {key?.source === "vault" && <p className="meta-line">Your saved {key.keyCount > 1 ? "keys stay" : "key stays"} hidden. Leave this blank to keep using {key.keyCount > 1 ? "them" : "it"}.</p>}
                        <div className="input-row">
                          <input
                            type="password"
                            className="input"
                            aria-label={`${name} API key`}
                            value={draft}
                            onChange={(e) => (gemini ? onGeminiKeyChange : onGroqKeyChange)(e.target.value)}
                            placeholder={key?.source === "vault" ? `Paste a replacement ${name} key` : `Paste your ${name} API key`}
                            autoComplete="off"
                            spellCheck={false}
                          />
                          <button
                            type="button"
                            className="btn btn--primary"
                            disabled={busy !== null || !draft.trim()}
                            onClick={() => onSaveKeys(provider, draft)}
                          >
                            {key?.source === "vault" ? (key.keyCount > 1 ? "Replace all keys" : "Replace key") : "Save key"}
                          </button>
                        </div>
                        <button
                          type="button"
                          className="btn-link provider-key-link"
                          onClick={() => void invoke("open_decibeat_link", { kind: gemini ? "gemini_key" : "groq_key" }).catch(() => {})}
                        >
                        Get a {name} key ↗
                        </button>
                      </div>
                    </details>

                    <details className="preferences-options">
                      <summary>Model choices</summary>
                      <div className="form-stack">
                        <div className="two-col">
                          <label className="field">
                            <span className="field-label">{name} model</span>
                            <select
                              disabled={busy !== null}
                              value={main}
                              onChange={(e) => {
                                const next = e.target.value;
                                const other = next === backup ? main : backup;
                                onPersistSettings(
                                  gemini
                                    ? { primaryModel: next, fallbackModel: other }
                                    : { groqModel: next, groqFallbackModel: other },
                                );
                              }}
                            >
                              {models.map((id) => <option key={id} value={id}>{modelLabel(id)}</option>)}
                            </select>
                          </label>
                          {models.length > 2 ? (
                            <label className="field">
                              <span className="field-label">Backup model</span>
                              <select
                                disabled={busy !== null}
                                value={backup}
                                onChange={(e) =>
                                  onPersistSettings(
                                    gemini
                                      ? { fallbackModel: e.target.value }
                                      : { groqFallbackModel: e.target.value },
                                  )
                                }
                              >
                                {models.filter((id) => id !== main).map((id) => (
                                  <option key={id} value={id}>{modelLabel(id)}</option>
                                ))}
                              </select>
                            </label>
                          ) : (
                            <div className="field">
                              <span className="field-label">Automatic backup</span>
                              <span className="meta-line">{modelLabel(backup)}</span>
                            </div>
                          )}
                        </div>
                        {gemini && models.length >= 2 && (main !== models[0] || backup !== models[1]) && (
                          <div className="actions-inline">
                            <button
                              type="button"
                              className="btn"
                              disabled={busy !== null}
                              onClick={() =>
                                onPersistSettings({
                                  primaryModel: models[0],
                                  fallbackModel: models[1],
                                })
                              }
                            >
                              Use recommended models
                            </button>
                            <span className="meta-line">{modelLabel(models[0])} with {modelLabel(models[1])} as backup</span>
                          </div>
                        )}
                        {!gemini && (
                          <label className="field">
                            <span className="field-label">Speech recognition</span>
                            <select
                              value={settings.groqSttModel}
                              disabled={busy !== null || !settings.groqEnabled}
                              onChange={(e) => onPersistSettings({ groqSttModel: e.target.value })}
                            >
                              <option value="">Gemini</option>
                              {data?.availableSpeechModels?.map((id) => (
                                <option key={id} value={id}>{modelLabel(id)}</option>
                              ))}
                            </select>
                          </label>
                        )}
                      </div>
                    </details>
                  </div>
                </section>
              );
            })}

            {data?.catalog && vault && (
              <ModelPicker
                catalog={data.catalog}
                settings={settings}
                vault={vault}
                busy={busy !== null}
                onVaultChange={onVaultChange}
                onPersistSettings={onPersistSettings}
              />
            )}
          </div>
        </div>
      )}

      {tab === "General" && (
        <div className="settings-list">
          <section className="settings-section">
            <h2 className="settings-heading">Recording &amp; startup</h2>
            <div className="settings-rows">
              <div className="toggle-line">
                <div className="toggle-copy">
                  <span className="toggle-title">Start or stop recording</span>
                  <span className="toggle-sub">Starts and stops the active mode in any app. Now using <strong>{MODES[settings.activeMode].label}</strong>. Decibeat starts in Dictate.</span>
                </div>
                <select
                  aria-label="Start or stop recording"
                  disabled={busy !== null}
                  className="select select--compact"
                  value={settings.hotkey}
                  onChange={(e) =>
                    onPersistSettings(
                      { hotkey: e.target.value },
                      `Shortcut set to ${e.target.value}.`,
                    )
                  }
                >
                  {(data?.availableHotkeys ?? []).map((hk) => {
                    const usedElsewhere =
                      hk === settings.rawHotkey ||
                      hk === settings.toggleLangHotkey ||
                      hk === settings.cycleLangHotkey ||
                      hk === settings.modeDictateHotkey ||
                      hk === settings.modeActionHotkey ||
                      hk === settings.modeControlHotkey ||
                      hk === settings.modeResearchHotkey;
                    return (
                      <option key={hk} value={hk} disabled={usedElsewhere}>
                        {usedElsewhere ? `${hk} (in use)` : hk}
                      </option>
                    );
                  })}
                </select>
              </div>
              <div className="toggle-line">
                <div className="toggle-copy">
                  <span className="toggle-title">Paste automatically</span>
                  <span className="toggle-sub">Insert your words where you’re typing.</span>
                </div>
                <Switch
                  checked={settings.autoPaste}
                  label="Toggle auto-paste"
                  onToggle={() => onPersistSettings({ autoPaste: !settings.autoPaste })}
                />
              </div>
              <div className="toggle-line">
                <div className="toggle-copy">
                  <span className="toggle-title">Start with Windows</span>
                  <span className="toggle-sub">Starts quietly in the tray and floating pet with no popup window.</span>
                </div>
                <Switch
                  checked={autostart}
                  disabled={busy === "autostart"}
                  label="Toggle Start with Windows"
                  onToggle={onToggleAutostart}
                />
              </div>
            </div>
          </section>

          <section className="settings-section">
            <div className="toggle-line">
              <div className="toggle-copy">
                <label className="toggle-title" htmlFor="transition-style">Page animations</label>
                <span className="toggle-sub">
                  {window.matchMedia("(prefers-reduced-motion: reduce)").matches
                    ? "Windows reduced motion is on — animations stay off automatically."
                    : "Choose Off to switch pages instantly."}
                </span>
              </div>
              <select
                id="transition-style"
                className="select select--compact"
                value={settings.transitionStyle}
                disabled={busy === "settings"}
                onChange={(event) =>
                  onPersistSettings({ transitionStyle: event.target.value as TransitionStyle })
                }
              >
                <option value="off">Off (no animation)</option>
                <option value="nib_flow">Slide</option>
                <option value="sea_glass_swell">Swell</option>
                <option value="edge_morph">From the edge</option>
                <option value="subtle">Subtle</option>
              </select>
            </div>
          </section>
        </div>
      )}

      {tab === "Floating mic" && (
        <section className="settings-section mic-settings-layout">
          <div className="mic-preview-col">
            <div className="mic-preview" aria-label="Floating pet layout preview">
              <span className="mic-preview-badge">AI Action</span>
              <span className="mic-preview-pet" aria-hidden="true">●</span>
              <span className="mic-preview-bars" aria-hidden="true"><i /><i /><i /></span>
              <span className="mic-preview-btns" aria-hidden="true"><span>■</span><span>×</span></span>
            </div>
            <p className="meta-line">
              Hover the sliders beside your pet to switch modes. Live bars appear while recording.
            </p>
          </div>
          <div className="settings-rows">
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Floating microphone</span>
                <span className="toggle-sub">Start dictation without leaving your active app.</span>
              </div>
              <Switch
                checked={settings.overlayEnabled}
                label="Show floating microphone"
                onToggle={() => onPersistSettings({ overlayEnabled: !settings.overlayEnabled })}
              />
            </div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Microphone shape</span>
                <span className="toggle-sub">Slim edge bar or movable floating button.</span>
              </div>
              <select
                aria-label="Microphone shape"
                className="select select--compact"
                value={settings.handleStyle}
                onChange={(e) =>
                  onPersistSettings({ handleStyle: e.target.value as "bump" | "capsule" })
                }
              >
                <option value="bump">Edge bar</option>
                <option value="capsule">Floating button</option>
              </select>
            </div>
            <label className="toggle-line">
              <span className="toggle-copy">
                <span className="toggle-title">Pet size</span>
                <span className="toggle-sub">Classic shows the Decibeat icon instead of a pet.</span>
              </span>
              <select
                className="select select--compact"
                aria-label="Pet size"
                value={settings.petSize}
                onChange={(e) => onPersistSettings({ petSize: Number(e.target.value) })}
              >
                <option value={56}>Small</option>
                <option value={76}>Medium</option>
                <option value={88}>Large</option>
                <option value={104}>Extra large</option>
                <option value={0}>Classic (app icon)</option>
              </select>
            </label>
            {settings.handleStyle === "bump" && (
              <div className="toggle-line">
                <div className="toggle-copy">
                  <span className="toggle-title">Screen edge</span>
                  <span className="toggle-sub">Drag the bar to move it anytime.</span>
                </div>
                <select
                  aria-label="Screen edge"
                  className="select select--compact"
                  value={
                    settings.handleEdge === data?.taskbarEdge
                      ? data.taskbarEdge === "bottom"
                        ? "top"
                        : data.taskbarEdge === "top"
                          ? "bottom"
                          : data.taskbarEdge === "left"
                            ? "right"
                            : "left"
                      : settings.handleEdge
                  }
                  onChange={(e) =>
                    onPersistSettings({
                      handleEdge: e.target.value as "top" | "bottom" | "left" | "right",
                    })
                  }
                >
                  {(["top", "bottom", "left", "right"] as const).map((edge) => {
                    const isTaskbar = data?.taskbarEdge === edge;
                    const label = edge[0].toUpperCase() + edge.slice(1);
                    return (
                      <option key={edge} value={edge} disabled={isTaskbar}>
                        {isTaskbar ? `${label} (Taskbar)` : label}
                      </option>
                    );
                  })}
                </select>
              </div>
            )}
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Hide in full screen</span>
                <span className="toggle-sub">Keep out of presentations and videos.</span>
              </div>
              <Switch
                checked={settings.autoHideFullscreen}
                label="Toggle fullscreen auto-hide"
                onToggle={() => onPersistSettings({ autoHideFullscreen: !settings.autoHideFullscreen })}
              />
            </div>
          </div>
        </section>
      )}

      {tab === "History" && (
        <section className="settings-list history-data-panel">
          <div className="settings-section">
            <h2 className="settings-heading">Local history cleanup</h2>
            <p className="meta-line">
              These actions permanently remove entries from this PC only. Quick Notes, saved phrases, dictionary words, and data already sent to your AI provider are not affected.
            </p>
            <div className="settings-rows">
              <div className="toggle-line">
                <div className="toggle-copy">
                  <span className="toggle-title">Delete hidden entries</span>
                  <span className="toggle-sub">Removes only entries you previously hid from Desk or AI Action.</span>
                </div>
                <button type="button" className="btn" onClick={() => setClear("hidden")}>
                  Delete hidden entries
                </button>
              </div>
              <div className="toggle-line">
                <div className="toggle-copy">
                  <span className="toggle-title">Clear all history</span>
                  <span className="toggle-sub">Removes every saved dictation and AI reply, including hidden entries.</span>
                </div>
                <button type="button" className="btn btn--danger" onClick={() => setClear("all")}>
                  Clear all history
                </button>
              </div>
            </div>
            {clear && (
              <div className="confirm-strip" role="alertdialog" aria-label="Confirm history deletion">
                <strong>
                  {clear === "all"
                    ? "Delete all history, including hidden entries, permanently?"
                    : "Delete only hidden entries permanently?"}
                </strong>
                <div className="actions-inline">
                  <button type="button" className="btn" autoFocus onClick={() => setClear(null)}>
                    Cancel
                  </button>
                  <button
                    type="button"
                    className="btn btn--danger"
                    onClick={() => {
                      if (clear === "all") onClearArchive();
                      else onPurgeDismissed();
                      setClear(null);
                    }}
                  >
                    Yes, delete
                  </button>
                </div>
              </div>
            )}
          </div>
        </section>
      )}

      {tab === "App" && (
        <section className="about-panel" aria-label="About Decibeat">
          <div className="about-head">
            <h2 className="settings-heading">Decibeat</h2>
            <span className="count-pill tabular">v{data?.version ?? "0.5.8"}</span>
          </div>
          <div className="settings-rows">
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Hide to tray</span>
                <span className="toggle-sub">Closes this window while voice shortcuts and the floating mic keep running.</span>
              </div>
              <button type="button" className="btn" onClick={onHideToTray}>
                <MinimizeIcon />
                Hide to tray
              </button>
            </div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Quit Decibeat</span>
                <span className="toggle-sub">Stops all voice shortcuts, background listening, and the floating mic.</span>
              </div>
              <button type="button" className="btn btn--danger" onClick={onQuit}>
                <PowerIcon />
                Quit Decibeat
              </button>
            </div>
          </div>
        </section>
      )}
    </>
  );
}
