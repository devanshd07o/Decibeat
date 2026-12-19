import { MinimizeIcon, PowerIcon } from "../components/Icons";
import { Switch } from "../components/Switch";
import { geminiModelLabel, groqModelLabel } from "../lib/format";
import type {
  AppSettings,
  BootstrapPayload,
  ConnectionTestResult,
  VaultStatus,
} from "../types";

export function EngineView({
  data,
  settings,
  vault,
  autostart,
  groqKeyDraft,
  geminiKeyDraft,
  groqSttDraft,
  busy,
  groqTest,
  geminiTest,
  onGroqKeyChange,
  onGeminiKeyChange,
  onGroqSttChange,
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
  settings: AppSettings;
  vault: VaultStatus | null;
  autostart: boolean;
  groqKeyDraft: string;
  geminiKeyDraft: string;
  groqSttDraft: string;
  busy: string | null;
  groqTest: ConnectionTestResult | null;
  geminiTest: ConnectionTestResult | null;
  onGroqKeyChange: (val: string) => void;
  onGeminiKeyChange: (val: string) => void;
  onGroqSttChange: (val: string) => void;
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
  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Preferences</h1>
          <p className="view-sub">
            Voice engines, floating Edge Bump behavior, OS shortcuts, and local
            storage controls.
          </p>
        </div>
      </div>

      <div>
        <div className="settings-band">
          <div className="settings-side">
            <h2 className="settings-heading">Fast Voice Engine</h2>
            <p className="settings-desc">
              Ultra-fast refinement (~500–1000 t/s free tier). Runs Refinement v2
              after audio STT or direct Groq STT if configured.
            </p>
          </div>
          <div className="form-stack">
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Enable Groq refinement</span>
                <span className="toggle-sub">
                  Source: {vault?.groq.source ?? "none"}
                  {vault?.groq.previews.length
                    ? ` · ${vault.groq.previews.join(", ")}`
                    : ""}
                </span>
              </div>
              <Switch
                checked={settings.groqEnabled}
                disabled={busy === "settings"}
                label="Enable Groq refinement"
                onToggle={() =>
                  onPersistSettings({ groqEnabled: !settings.groqEnabled })
                }
              />
            </div>
            <div className="input-row">
              <input
                type="password"
                className="input"
                value={groqKeyDraft}
                onChange={(e) => onGroqKeyChange(e.target.value)}
                placeholder="gsk_… key from console.groq.com/keys"
                autoComplete="off"
                spellCheck={false}
              />
              <button
                type="button"
                className="btn btn--primary"
                disabled={busy === "save-groq" || !groqKeyDraft.trim()}
                onClick={() => onSaveKeys("groq", groqKeyDraft)}
              >
                Save
              </button>
              <button
                type="button"
                className="btn"
                disabled={busy === "test-groq" || !vault?.groq.configured}
                onClick={() => onTest("groq")}
              >
                {busy === "test-groq" ? "Testing…" : "Test"}
              </button>
              {vault?.groq.source === "vault" && (
                <button
                  type="button"
                  className="btn btn--danger"
                  onClick={() => onClearKeys("groq")}
                >
                  Clear
                </button>
              )}
            </div>
            {groqTest && (
              <p className={`meta-line ${groqTest.ok ? "meta-ok" : ""}`}>
                {groqTest.model}: {groqTest.message}
              </p>
            )}
            <div className="two-col">
              <label className="field">
                <span className="field-label">Primary Groq model</span>
                <select
                  className="select"
                  value={settings.groqModel}
                  onChange={(e) =>
                    onPersistSettings(
                      { groqModel: e.target.value },
                      "Groq model updated.",
                    )
                  }
                >
                  {(data?.availableGroqModels ?? []).map((m) => (
                    <option key={m} value={m}>
                      {groqModelLabel(m)}
                    </option>
                  ))}
                </select>
              </label>
              <label className="field">
                <span className="field-label">Fallback Groq model</span>
                <select
                  className="select"
                  value={settings.groqFallbackModel}
                  onChange={(e) =>
                    onPersistSettings(
                      { groqFallbackModel: e.target.value },
                      "Groq fallback updated.",
                    )
                  }
                >
                  {(data?.availableGroqModels ?? []).map((m) => (
                    <option key={m} value={m}>
                      {groqModelLabel(m)}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <label className="field">
              <span className="field-label">
                Optional direct Groq STT audio model ID
              </span>
              <div className="input-row">
                <input
                  type="text"
                  className="input"
                  value={groqSttDraft}
                  onChange={(e) => onGroqSttChange(e.target.value)}
                  placeholder="Leave blank to use Gemini audio transcription"
                  spellCheck={false}
                />
                <button
                  type="button"
                  className="btn"
                  onClick={() =>
                    onPersistSettings(
                      { groqSttModel: groqSttDraft.trim() },
                      "STT override saved.",
                    )
                  }
                >
                  Apply
                </button>
              </div>
            </label>
          </div>
        </div>

        <div className="settings-band">
          <div className="settings-side">
            <h2 className="settings-heading">Audio Fallback</h2>
            <p className="settings-desc">
              Multimodal audio transcription and single-call fallback. Source:{" "}
              {vault?.gemini.source ?? "none"}
              {vault?.gemini.previews.length
                ? ` · ${vault.gemini.previews.join(", ")}`
                : ""}
              .
            </p>
          </div>
          <div className="form-stack">
            <div className="input-row">
              <input
                type="password"
                className="input"
                value={geminiKeyDraft}
                onChange={(e) => onGeminiKeyChange(e.target.value)}
                placeholder="Override Gemini key(s) in Credential Vault"
                autoComplete="off"
                spellCheck={false}
              />
              <button
                type="button"
                className="btn btn--primary"
                disabled={busy === "save-gemini" || !geminiKeyDraft.trim()}
                onClick={() => onSaveKeys("gemini", geminiKeyDraft)}
              >
                Save
              </button>
              <button
                type="button"
                className="btn"
                disabled={busy === "test-gemini" || !vault?.gemini.configured}
                onClick={() => onTest("gemini")}
              >
                {busy === "test-gemini" ? "Testing…" : "Test"}
              </button>
              {vault?.gemini.source === "vault" && (
                <button
                  type="button"
                  className="btn btn--danger"
                  onClick={() => onClearKeys("gemini")}
                >
                  Clear
                </button>
              )}
            </div>
            {geminiTest && (
              <p className={`meta-line ${geminiTest.ok ? "meta-ok" : ""}`}>
                {geminiTest.model}: {geminiTest.message}
              </p>
            )}
            <div className="two-col">
              <label className="field">
                <span className="field-label">Primary Gemini model</span>
                <select
                  className="select"
                  value={settings.primaryModel}
                  onChange={(e) =>
                    onPersistSettings(
                      { primaryModel: e.target.value },
                      "Gemini model updated.",
                    )
                  }
                >
                  {(data?.availableGeminiModels ?? []).map((m) => (
                    <option key={m} value={m}>
                      {geminiModelLabel(m)}
                    </option>
                  ))}
                </select>
              </label>
              <label className="field">
                <span className="field-label">Fallback Gemini model</span>
                <select
                  className="select"
                  value={settings.fallbackModel}
                  onChange={(e) =>
                    onPersistSettings(
                      { fallbackModel: e.target.value },
                      "Gemini fallback updated.",
                    )
                  }
                >
                  {(data?.availableGeminiModels ?? []).map((m) => (
                    <option key={m} value={m}>
                      {geminiModelLabel(m)}
                    </option>
                  ))}
                </select>
              </label>
            </div>
          </div>
        </div>

        <div className="settings-band">
          <div className="settings-side">
            <h2 className="settings-heading">Shortcuts &amp; Edge Bump</h2>
            <p className="settings-desc">
              Global trigger, 3D liquid-jelly edge bump or capsule, paste
              injection, and silent boot.
            </p>
          </div>
          <div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Global hotkey</span>
                <span className="toggle-sub">Toggle dictation from any app.</span>
              </div>
              <select
                aria-label="Global dictation hotkey"
                className="select select--compact"
                value={settings.hotkey}
                onChange={(e) =>
                  onPersistSettings(
                    { hotkey: e.target.value },
                    `Hotkey set to ${e.target.value}.`,
                  )
                }
              >
                {(data?.availableHotkeys ?? []).map((hk) => (
                  <option key={hk} value={hk}>
                    {hk}
                  </option>
                ))}
              </select>
            </div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Floating Handle</span>
                <span className="toggle-sub">
                  Compact translucent 3D Win32 handle; zero focus steal.
                </span>
              </div>
              <Switch
                checked={settings.overlayEnabled}
                label="Toggle Floating Handle"
                onToggle={() =>
                  onPersistSettings({ overlayEnabled: !settings.overlayEnabled })
                }
              />
            </div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Handle style</span>
                <span className="toggle-sub">
                  Edge Bump docks on any screen edge and expands on hover.
                </span>
              </div>
              <select
                aria-label="Floating handle style"
                className="select select--compact"
                value={settings.handleStyle}
                onChange={(e) =>
                  onPersistSettings({
                    handleStyle: e.target.value as "bump" | "capsule",
                  })
                }
              >
                <option value="bump">Slim 3D Edge Bump</option>
                <option value="capsule">3D Box Capsule</option>
              </select>
            </div>
            {settings.handleStyle === "bump" && (
              <div className="toggle-line">
                <div className="toggle-copy">
                  <span className="toggle-title">Docked edge</span>
                  <span className="toggle-sub">
                    Drag the bump freely to snap to any edge, or pick here.
                  </span>
                </div>
                <select
                  aria-label="Edge bump dock side"
                  className="select select--compact"
                  value={settings.handleEdge}
                  onChange={(e) =>
                    onPersistSettings({
                      handleEdge: e.target.value as
                        | "top"
                        | "bottom"
                        | "left"
                        | "right",
                    })
                  }
                >
                  <option value="top">Top</option>
                  <option value="bottom">Bottom</option>
                  <option value="left">Left</option>
                  <option value="right">Right</option>
                </select>
              </div>
            )}
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Auto-hide during fullscreen video</span>
                <span className="toggle-sub">
                  Hides automatically while watching videos or presenting.
                </span>
              </div>
              <Switch
                checked={settings.autoHideFullscreen}
                label="Toggle fullscreen auto-hide"
                onToggle={() =>
                  onPersistSettings({
                    autoHideFullscreen: !settings.autoHideFullscreen,
                  })
                }
              />
            </div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Auto-paste into active app</span>
                <span className="toggle-sub">
                  Unicode Ctrl+V injection with clipboard restore.
                </span>
              </div>
              <Switch
                checked={settings.autoPaste}
                label="Toggle auto-paste"
                onToggle={() =>
                  onPersistSettings({ autoPaste: !settings.autoPaste })
                }
              />
            </div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Start with Windows</span>
                <span className="toggle-sub">
                  Silent tray boot (~16 MB idle, 0 WebView2 overhead).
                </span>
              </div>
              <Switch
                checked={autostart}
                disabled={busy === "autostart"}
                label="Toggle Start with Windows"
                onToggle={onToggleAutostart}
              />
            </div>
          </div>
        </div>

        <div className="settings-band">
          <div className="settings-side">
            <h2 className="settings-heading">Storage &amp; Lifecycle</h2>
            <p className="settings-desc">
              Failed audio retry stays strictly in RAM and wipes automatically
              on success or exit. Manage local archive below.
            </p>
          </div>
          <div className="actions-inline">
            <button type="button" className="btn" onClick={onPurgeDismissed}>
              Purge dismissed
            </button>
            <button
              type="button"
              className="btn btn--danger"
              onClick={onClearArchive}
            >
              Clear archive
            </button>
            <button type="button" className="btn" onClick={onHideToTray}>
              <MinimizeIcon />
              Hide to Tray
            </button>
            <button type="button" className="btn btn--danger" onClick={onQuit}>
              <PowerIcon />
              Quit Decibeat
            </button>
          </div>
        </div>
      </div>
    </>
  );
}
