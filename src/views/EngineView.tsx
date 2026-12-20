import { useEffect, useMemo, useState } from "react";
import { MinimizeIcon, PowerIcon } from "../components/Icons";
import { Switch } from "../components/Switch";
import { ModelPicker } from "../components/ModelPicker";
import { modelLabel } from "../lib/format";
import type {
  AppSettings,
  BootstrapPayload,
  ConnectionTestResult,
  PersonalProfile,
  TransitionStyle,
  VaultStatus,
} from "../types";

const CODING_LANG_PRESETS = [
  "Java",
  "Python",
  "JavaScript",
  "TypeScript",
  "C++",
  "C#",
  "Go",
  "Rust",
  "Kotlin",
  "Swift",
];

const PROFILE_FIELDS: {
  key: keyof Omit<PersonalProfile, "shareWithAi">;
  label: string;
  placeholder: string;
  type?: string;
}[] = [
  { key: "fullName", label: "Full name", placeholder: "e.g. Devansh Sharma" },
  { key: "role", label: "Role", placeholder: "e.g. Software Engineer" },
  { key: "company", label: "Company", placeholder: "e.g. Acme Labs" },
  { key: "email", label: "Email", placeholder: "e.g. name@company.com", type: "email" },
  { key: "phone", label: "Phone", placeholder: "e.g. +91 98765 43210", type: "tel" },
  { key: "website", label: "Website", placeholder: "e.g. https://your-site.com", type: "url" },
  { key: "linkedin", label: "LinkedIn", placeholder: "e.g. https://linkedin.com/in/your-name", type: "url" },
  { key: "github", label: "GitHub", placeholder: "e.g. https://github.com/your-name", type: "url" },
];

export function EngineView({
  data,
  onVaultChange,
  settings,
  profile,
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
  onSaveProfile,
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
  profile: PersonalProfile;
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
  onSaveProfile: (profile: PersonalProfile) => void;
  onSaveKeys: (provider: "gemini" | "groq", raw: string) => void;
  onClearKeys: (provider: "gemini" | "groq") => void;
  onTest: (provider: "gemini" | "groq") => void;
  onToggleAutostart: () => void;
  onPurgeDismissed: () => void;
  onClearArchive: () => void;
  onHideToTray: () => void;
  onQuit: () => void;
}) {
  const [confirmClearAll, setConfirmClearAll] = useState(false);
  const [profileDraft, setProfileDraft] = useState<PersonalProfile>(profile);
  const [codingLangDraft, setCodingLangDraft] = useState(settings.preferredCodingLang);

  useEffect(() => {
    setProfileDraft(profile);
  }, [profile]);
  useEffect(() => {
    setCodingLangDraft(settings.preferredCodingLang);
  }, [settings.preferredCodingLang]);

  const profileDirty = useMemo(
    () => JSON.stringify(profileDraft) !== JSON.stringify(profile),
    [profileDraft, profile],
  );

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Preferences</h1>
          <p className="view-sub">
            Choose how you dictate and where your words appear.
          </p>
        </div>
        <div className="field">
          <label className="field-label" htmlFor="transition-style">Transition Style</label>
          <select
            id="transition-style"
            className="select select--compact"
            value={settings.transitionStyle}
            disabled={busy === "settings"}
            onChange={(event) =>
              onPersistSettings({ transitionStyle: event.target.value as TransitionStyle })
            }
          >
            <option value="nib_flow">Nib Flow</option>
            <option value="sea_glass_swell">Sea-Glass Swell</option>
            <option value="edge_morph">Edge Morph</option>
            <option value="subtle">Subtle</option>
          </select>
          <span className="motion-note meta-line">Windows reduced motion is on.</span>
        </div>
      </div>

      <div>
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
        {(["gemini", "groq"] as const).map((provider) => {
          const gemini = provider === "gemini";
          const name = gemini ? "Gemini" : "Groq";
          const key = vault?.[provider];
          const draft = gemini ? geminiKeyDraft : groqKeyDraft;
          const result = gemini ? geminiTest : groqTest;
          const models = (gemini ? data?.availableGeminiModels : data?.availableGroqModels) ?? [];
          const main = gemini ? settings.primaryModel : settings.groqModel;
          const backup = gemini ? settings.fallbackModel : settings.groqFallbackModel;
          const usingWhisper = settings.groqEnabled && vault?.groq.configured && settings.groqSttModel;

          return (
            <section className="settings-band" key={provider}>
              <div className="settings-side">
                <h2 className="settings-heading">{name}</h2>
                <p className="settings-desc">
                  {settings.writer?.useProviderAudio
                    ? "Available when you switch back to your usual speech settings."
                    : gemini
                    ? usingWhisper
                      ? "Types your words if Groq is unavailable."
                      : "Turns your speech into text."
                    : settings.writer
                      ? "Use Whisper for speech recognition or switch back to Automatic for text cleanup."
                      : "Optional. Tidies up punctuation and removes repeated words."}
                </p>
              </div>
              <div className="form-stack">
                {!gemini && (
                  <div className="toggle-line">
                    <span className="toggle-title">Use Groq</span>
                    <Switch
                      checked={settings.groqEnabled}
                      disabled={busy !== null}
                      label="Use Groq"
                      onToggle={() => onPersistSettings({ groqEnabled: !settings.groqEnabled })}
                    />
                  </div>
                )}
                {key?.configured && (
                  <div className="provider-status">
                    <span>{key.source === "env" ? "Using a key from Windows" : "Key saved on this PC"}</span>
                    <button
                      type="button"
                      className="btn"
                      disabled={busy !== null}
                      aria-label={`Test ${name} connection`}
                      onClick={() => onTest(provider)}
                    >
                      {busy === `test-${provider}` ? "Checking…" : "Test connection"}
                    </button>
                  </div>
                )}
                {result && result.model === main && (
                  <p role="status" className={`meta-line ${result.ok ? "meta-ok" : ""}`}>
                    {result.message}
                  </p>
                )}
                <details className="preferences-options" key={key?.source} open={!key?.configured}>
                  <summary>{key?.configured ? "Manage key" : `Connect ${name}`}</summary>
                  <div className="input-row">
                    <input
                      type="password"
                      className="input"
                      aria-label={`${name} API key`}
                      value={draft}
                      onChange={(e) => (gemini ? onGeminiKeyChange : onGroqKeyChange)(e.target.value)}
                      placeholder={`Paste your ${name} API key`}
                      autoComplete="off"
                      spellCheck={false}
                    />
                    <button
                      type="button"
                      className="btn btn--primary"
                      disabled={busy !== null || !draft.trim()}
                      onClick={() => onSaveKeys(provider, draft)}
                    >
                      {key?.configured ? "Replace key" : "Save key"}
                    </button>
                    {key?.source === "vault" && (
                      <button
                        type="button"
                        className="btn"
                        disabled={busy !== null}
                        onClick={() => onClearKeys(provider)}
                      >
                        Remove key
                      </button>
                    )}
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
                            onPersistSettings(gemini
                              ? { primaryModel: next, fallbackModel: other }
                              : { groqModel: next, groqFallbackModel: other });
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
                            onChange={(e) => onPersistSettings(gemini
                              ? { fallbackModel: e.target.value }
                              : { groqFallbackModel: e.target.value })}
                          >
                            {models.filter((id) => id !== main).map((id) => (
                              <option key={id} value={id}>{modelLabel(id)}</option>
                            ))}
                          </select>
                        </label>
                      ) : (
                        <div className="field">
                          <span className="field-label">Automatic backup</span>
                          <span>{modelLabel(backup)}</span>
                        </div>
                      )}
                    </div>
                    {gemini && models.length >= 2 && (main !== models[0] || backup !== models[1]) && (
                      <div className="actions-inline">
                        <button
                          type="button"
                          className="btn"
                          disabled={busy !== null}
                          onClick={() => onPersistSettings({
                            primaryModel: models[0],
                            fallbackModel: models[1],
                          })}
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

        <div className="settings-band">
          <div className="settings-side">
            <h2 className="settings-heading">Dictation controls</h2>
            <p className="settings-desc">
              Choose a shortcut and a place for the microphone.
            </p>
          </div>
          <div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Keyboard shortcut</span>
                <span className="toggle-sub">Start or stop dictation in any app. More hotkeys in Shortcuts.</span>
              </div>
              <select
                aria-label="Dictation shortcut"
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
                    hk === settings.modeControlHotkey;
                  return (
                    <option key={hk} value={hk} disabled={usedElsewhere}>
                      {hk}
                    </option>
                  );
                })}
              </select>
            </div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Floating microphone</span>
                <span className="toggle-sub">
                  Start dictation without leaving your app.
                </span>
              </div>
              <Switch
                checked={settings.overlayEnabled}
                label="Show floating microphone"
                onToggle={() =>
                  onPersistSettings({ overlayEnabled: !settings.overlayEnabled })
                }
              />
            </div>
            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Microphone shape</span>
                <span className="toggle-sub">
                  Choose a slim bar or a button you can move.
                </span>
              </div>
              <select
                aria-label="Microphone shape"
                className="select select--compact"
                value={settings.handleStyle}
                onChange={(e) =>
                  onPersistSettings({
                    handleStyle: e.target.value as "bump" | "capsule",
                  })
                }
              >
                <option value="bump">Edge bar</option>
                <option value="capsule">Floating button</option>
              </select>
            </div>
            <label className="toggle-line">
              <span className="toggle-copy">
                <span className="toggle-title">Pet size</span>
                <span className="toggle-sub">Shows your active pet on the edge bar and floating button. Classic shows the app icon.</span>
              </span>
              <select className="select select--compact" aria-label="Pet size" value={settings.petSize}
                onChange={e => onPersistSettings({ petSize: Number(e.target.value) })}>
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
                  <span className="toggle-sub">
                    You can also drag the bar to any edge.
                  </span>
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
                      handleEdge: e.target.value as
                        | "top"
                        | "bottom"
                        | "left"
                        | "right",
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
                <span className="toggle-sub">
                  Keep the microphone out of presentations and videos.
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
                <span className="toggle-title">Paste automatically</span>
                <span className="toggle-sub">
                  Insert your words where you’re typing.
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
                  Run in the background when you sign in.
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

        <section className="settings-band" aria-label="Personal and coding defaults">
          <div className="settings-side">
            <h2 className="settings-heading">Personal &amp; coding defaults</h2>
            <p className="settings-desc">
              Set your default coding language and saved details so AI Action auto-fills them cleanly.
            </p>
          </div>
          <div className="form-stack">
            <div className="input-row coding-lang-row">
              <label className="field">
                <span className="field-label">Default coding language</span>
                <input
                  type="text"
                  list="decibeat-coding-langs"
                  className="input"
                  value={codingLangDraft}
                  onChange={(e) => setCodingLangDraft(e.target.value)}
                  placeholder="e.g. Java, TypeScript, Python"
                />
                <datalist id="decibeat-coding-langs">
                  {CODING_LANG_PRESETS.map((lang) => (
                    <option key={lang} value={lang} />
                  ))}
                </datalist>
              </label>
              <button
                type="button"
                className="btn btn--primary"
                disabled={busy === "settings" || codingLangDraft.trim() === settings.preferredCodingLang}
                onClick={() =>
                  onPersistSettings(
                    { preferredCodingLang: codingLangDraft.trim() },
                    codingLangDraft.trim()
                      ? `Default coding language set to ${codingLangDraft.trim()}.`
                      : "Default coding language cleared.",
                  )
                }
              >
                Save language
              </button>
            </div>

            <div className="toggle-line">
              <div className="toggle-copy">
                <span className="toggle-title">Auto-fill personal details in AI Action</span>
                <span className="toggle-sub">
                  Uses only relevant fields (name, email, links). History is never shared.
                </span>
              </div>
              <Switch
                checked={profileDraft.shareWithAi}
                disabled={busy === "profile"}
                label="Auto-fill personal details in AI Action"
                onToggle={() => {
                  const next = { ...profileDraft, shareWithAi: !profileDraft.shareWithAi };
                  setProfileDraft(next);
                  onSaveProfile(next);
                }}
              />
            </div>

            <details className="preferences-options">
              <summary>Personal details (name, email, links)</summary>
              <div className="form-stack">
                <div className="profile-grid">
                  {PROFILE_FIELDS.map(({ key, label, placeholder, type }) => (
                    <label className="field" key={key}>
                      <span className="field-label">{label}</span>
                      <input
                        type={type ?? "text"}
                        className="input"
                        value={profileDraft[key]}
                        onChange={(e) =>
                          setProfileDraft((prev) => ({ ...prev, [key]: e.target.value }))
                        }
                        placeholder={placeholder}
                      />
                    </label>
                  ))}
                </div>
                <label className="field">
                  <span className="field-label">Short bio or note</span>
                  <input
                    type="text"
                    className="input"
                    value={profileDraft.extraNote}
                    onChange={(e) =>
                      setProfileDraft((prev) => ({ ...prev, extraNote: e.target.value }))
                    }
                    placeholder="e.g. Based in India, Java backend engineer"
                  />
                </label>
                <div className="actions-inline">
                  <button
                    type="button"
                    className="btn btn--primary"
                    disabled={!profileDirty || busy === "profile"}
                    onClick={() => onSaveProfile(profileDraft)}
                  >
                    {busy === "profile" ? "Saving…" : "Save details"}
                  </button>
                </div>
              </div>
            </details>
          </div>
        </section>

        <div className="settings-band">
          <div className="settings-side">
            <h2 className="settings-heading">History &amp; app</h2>
            <p className="settings-desc">
              Captures stay on this PC. If dictation fails, you can retry until you quit.
            </p>
          </div>
          <div className="actions-inline">
            <button type="button" className="btn" onClick={onPurgeDismissed}>
              Delete dismissed
            </button>
            {confirmClearAll ? (
              <span className="actions-inline" role="group" aria-label="Delete all captures permanently?">
                <span className="meta-line">Delete all captures permanently?</span>
                <button
                  type="button"
                  className="btn btn--danger"
                  onClick={() => {
                    setConfirmClearAll(false);
                    onClearArchive();
                  }}
                >
                  Yes, delete all
                </button>
                <button
                  type="button"
                  className="btn"
                  onClick={() => setConfirmClearAll(false)}
                >
                  Cancel
                </button>
              </span>
            ) : (
              <button
                type="button"
                className="btn btn--danger"
                onClick={() => setConfirmClearAll(true)}
              >
                Delete all captures
              </button>
            )}
            <button type="button" className="btn" onClick={onHideToTray}>
              <MinimizeIcon />
              Hide to tray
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
