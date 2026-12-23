import { LANGUAGE_OPTIONS } from "../lib/format";
import { MODE_IDS, MODES } from "../lib/modes";
import type { AppSettings } from "../types";

type HotkeyField =
  | "hotkey"
  | "rawHotkey"
  | "toggleLangHotkey"
  | "cycleLangHotkey"
  | "modeDictateHotkey"
  | "modeActionHotkey"
  | "modeControlHotkey"
  | "modeResearchHotkey";

interface ShortcutItem {
  field: HotkeyField;
  title: string;
  desc: string;
  optional: boolean;
}

const ALL_FIELDS: HotkeyField[] = [
  "hotkey",
  "rawHotkey",
  "toggleLangHotkey",
  "cycleLangHotkey",
  "modeDictateHotkey",
  "modeActionHotkey",
  "modeControlHotkey",
  "modeResearchHotkey",
];

const GROUPS: { title: string; desc: string; items: ShortcutItem[] }[] = [
  {
    title: "Recording",
    desc: "Skip cleanup and saved phrases when you want exact words.",
    items: [
      {
        field: "rawHotkey",
        title: "Type exact words",
        desc: "Skip AI cleanup and phrase expansion for this recording.",
        optional: true,
      },
    ],
  },
  {
    title: "Languages",
    desc: "Switch output language from any app without opening Decibeat.",
    items: [
      {
        field: "toggleLangHotkey",
        title: "Toggle English ↔ Hinglish",
        desc: "Flip between English and Roman Hinglish.",
        optional: true,
      },
      {
        field: "cycleLangHotkey",
        title: "Cycle all languages",
        desc: "Step through Roman Hinglish, Devanagari Hinglish, English, and Hindi.",
        optional: true,
      },
    ],
  },
  {
    title: "Modes",
    desc: "These shortcuts only select a mode. Use the recording shortcut above to start and stop.",
    items: [
      {
        field: "modeDictateHotkey",
        title: "Dictate",
        desc: "Type your words where the cursor is.",
        optional: true,
      },
      {
        field: "modeActionHotkey",
        title: "AI Action",
        desc: "Ask AI to write a reply, email, or code.",
        optional: true,
      },
      {
        field: "modeControlHotkey",
        title: "Control",
        desc: "Open apps and manage files by voice. Requires sign-in.",
        optional: true,
      },
      {
        field: "modeResearchHotkey",
        title: "Quick Notes",
        desc: "Save your words as a note without pasting them.",
        optional: true,
      },
    ],
  },
];

export function ShortcutsView({
  settings,
  availableHotkeys,
  busy,
  onPersistSettings,
}: {
  settings: AppSettings;
  availableHotkeys: string[];
  busy: boolean;
  onPersistSettings: (patch: Partial<AppSettings>, notice?: string) => void;
}) {
  const currentLang =
    LANGUAGE_OPTIONS.find((opt) => opt.id === settings.languageMode)?.label ??
    settings.languageMode;

  const renderSelect = ({ field, title, optional }: Pick<ShortcutItem, "field" | "title" | "optional">) => {
    const value = settings[field];
    const usedElsewhere = new Set(
      ALL_FIELDS.filter((f) => f !== field)
        .map((f) => settings[f])
        .filter((hk) => hk.length > 0),
    );
    return (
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
        {availableHotkeys.map((hk) => {
          const taken = usedElsewhere.has(hk);
          return (
            <option key={hk} value={hk} disabled={taken}>
              {taken ? `${hk} (in use)` : hk}
            </option>
          );
        })}
      </select>
    );
  };

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Shortcuts</h1>
          <p className="view-sub">
            Global hotkeys work even when Decibeat is hidden in the tray. Language: <strong>{currentLang}</strong>.
          </p>
        </div>
      </div>

      <section className="shortcut-hero" aria-label="Primary recording shortcut">
        <div className="toggle-copy">
          <span className="shortcut-eyebrow">Primary</span>
          <strong className="shortcut-hero-title">Start or stop recording</strong>
          <span className="toggle-sub">Starts and stops the active mode in any app. Now using <strong>{MODES[settings.activeMode].label}</strong>. Decibeat starts in Dictate.</span>
        </div>
        {renderSelect({ field: "hotkey", title: "Start or stop recording", optional: false })}
      </section>

      <div className="shortcut-groups">
        {GROUPS.map((group) => (
          <section className="settings-section" key={group.title}>
            <div className="settings-section-head">
              <h2 className="settings-heading">{group.title}</h2>
              <p className="meta-line">{group.desc}</p>
            </div>
            <div className="settings-rows">
              {group.items.map((item) => (
                <div className="toggle-line" key={item.field}>
                  <div className="toggle-copy">
                    <span className="toggle-title">{item.title}</span>
                    <span className="toggle-sub">{item.desc}</span>
                  </div>
                  {renderSelect(item)}
                </div>
              ))}
            </div>
          </section>
        ))}
      </div>

      <section className="settings-section">
        <h2 className="settings-heading">Voice guide</h2>
        <div className="voice-guide-grid">
          {MODE_IDS.map((id) => (
            <div className="voice-guide-card" key={id}>
              <div className="voice-guide-top">
                <strong>{id === "dictate" ? "Desk · Dictate" : MODES[id].label}</strong>
                <kbd className="keycap">{settings[MODES[id].key] || "Off"}</kbd>
              </div>
              <p className="meta-line">
                {MODES[id].hint}
                {id === "computer_use" ? " Sign-in required." : ""}
              </p>
            </div>
          ))}
        </div>
      </section>
    </>
  );
}
