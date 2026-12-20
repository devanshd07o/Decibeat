import { LANGUAGE_OPTIONS } from "../lib/format";
import type { AppSettings, Capabilities } from "../types";

type HotkeyField =
  | "hotkey"
  | "rawHotkey"
  | "toggleLangHotkey"
  | "cycleLangHotkey"
  | "modeDictateHotkey"
  | "modeActionHotkey"
  | "modeControlHotkey";

const SHORTCUT_ITEMS: {
  field: HotkeyField;
  title: string;
  desc: string;
  optional: boolean;
  requiresAction?: boolean;
  requiresControl?: boolean;
}[] = [
  {
    field: "hotkey",
    title: "Run active mode",
    desc: "Start or stop the active mode (Dictate, Action, or Control) in any app.",
    optional: false,
  },
  {
    field: "rawHotkey",
    title: "Dictate (Raw verbatim)",
    desc: "Paste exact words as transcribed, skipping AI cleanup and macro expansion.",
    optional: true,
  },
  {
    field: "toggleLangHotkey",
    title: "Toggle English ↔ Hinglish",
    desc: "Quickly switch output between English and Roman Hinglish from any app.",
    optional: true,
  },
  {
    field: "cycleLangHotkey",
    title: "Cycle all languages",
    desc: "Step through Hinglish (Roman), Hinglish (Devanagari), English, and Hindi.",
    optional: true,
  },
  {
    field: "modeDictateHotkey",
    title: "Mode: Dictate",
    desc: "Switch the active trigger to speech-to-text dictation.",
    optional: true,
  },
  {
    field: "modeActionHotkey",
    title: "Mode: Action",
    desc: "Switch the active trigger to AI Action & generation mode.",
    optional: true,
    requiresAction: true,
  },
  {
    field: "modeControlHotkey",
    title: "Mode: Control",
    desc: "Switch the active trigger to multi-step AI Computer Control.",
    optional: true,
    requiresControl: true,
  },
];

export function ShortcutsView({
  settings,
  capabilities,
  availableHotkeys,
  busy,
  onPersistSettings,
}: {
  settings: AppSettings;
  capabilities: Capabilities;
  availableHotkeys: string[];
  busy: boolean;
  onPersistSettings: (patch: Partial<AppSettings>, notice?: string) => void;
}) {
  const currentLang =
    LANGUAGE_OPTIONS.find((opt) => opt.id === settings.languageMode)?.label ??
    settings.languageMode;
  const visibleItems = SHORTCUT_ITEMS.filter(
    (item) =>
      (!item.requiresAction || capabilities.actionModeReady) &&
      (!item.requiresControl || capabilities.computerUseReady),
  );

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Shortcuts</h1>
          <p className="view-sub">
            Global hotkeys that work inside any Windows app. Active language:{" "}
            <strong>{currentLang}</strong>.
          </p>
        </div>
      </div>

      <section className="settings-band">
        <div className="settings-side">
          <h2 className="settings-heading">Dictation, modes &amp; language</h2>
          <p className="settings-desc">
            Each shortcut must use a unique key combination. Optional shortcuts can be set to Off.
          </p>
        </div>
        <div>
          {visibleItems.map(({ field, title, desc, optional }) => {
            const value = settings[field];
            const usedElsewhere = new Set(
              SHORTCUT_ITEMS.filter((item) => item.field !== field)
                .map((item) => settings[item.field])
                .filter((hk) => hk.length > 0),
            );
            return (
              <div className="toggle-line" key={field}>
                <div className="toggle-copy">
                  <span className="toggle-title">{title}</span>
                  <span className="toggle-sub">{desc}</span>
                </div>
                <select
                  aria-label={title}
                  className="select select--compact"
                  value={value}
                  disabled={busy}
                  onChange={(e) => {
                    const next = e.target.value;
                    onPersistSettings(
                      { [field]: next } as Partial<AppSettings>,
                      next ? `${title} set to ${next}.` : `${title} turned off.`,
                    );
                  }}
                >
                  {optional && <option value="">Off</option>}
                  {availableHotkeys.map((hk) => (
                    <option
                      key={hk}
                      value={hk}
                      disabled={usedElsewhere.has(hk)}
                    >
                      {hk}
                    </option>
                  ))}
                </select>
              </div>
            );
          })}
        </div>
      </section>

      <section className="settings-band">
        <div className="settings-side">
          <h2 className="settings-heading">Quick reference</h2>
          <p className="settings-desc">
            Press once to start listening and again to stop and paste.
          </p>
        </div>
        <div className="timeline">
          {visibleItems.map(({ field, title }) => (
            <div className="list-row" key={field}>
              <div className="list-main">
                <p className="list-title">{title}</p>
              </div>
              <kbd className="keycap">{settings[field] || "Off"}</kbd>
            </div>
          ))}
        </div>
      </section>
    </>
  );
}
