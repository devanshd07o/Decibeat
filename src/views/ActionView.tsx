import { ActionHistory, type HistoryProps } from "./ArchiveView";
import { useEffect, useMemo, useState } from "react";
import { Switch } from "../components/Switch";
import type { AppSettings, PersonalProfile, ActionTemplate } from "../types";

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
  { key: "fullName", label: "Full name", placeholder: "First and last name" },
  { key: "role", label: "Role", placeholder: "Job title or role" },
  { key: "company", label: "Company", placeholder: "Company or organisation" },
  { key: "email", label: "Email", placeholder: "name@example.com", type: "email" },
  { key: "phone", label: "Phone", placeholder: "+91 XXXXX XXXXX", type: "tel" },
  { key: "website", label: "Website", placeholder: "https://example.com", type: "url" },
  { key: "linkedin", label: "LinkedIn", placeholder: "https://linkedin.com/in/username", type: "url" },
  { key: "github", label: "GitHub", placeholder: "https://github.com/username", type: "url" },
];

export function ActionView({settings, profile, busy, onPersistSettings, onSaveProfile, voice, historyProps}: {
  historyProps: HistoryProps;
  settings: AppSettings;
  profile: PersonalProfile;
  busy: string | null;
  onPersistSettings: (patch: Partial<AppSettings>, notice?: string) => Promise<boolean>;
  onSaveProfile: (profile: PersonalProfile) => void;
  voice: React.ReactNode;
}) {
  const [profileDraft, setProfileDraft] = useState<PersonalProfile>(profile);
  const [codingLangDraft, setCodingLangDraft] = useState(settings.preferredCodingLang);
  const [isWide, setIsWide] = useState(() =>
    typeof window !== "undefined" ? window.matchMedia("(min-width: 961px)").matches : true,
  );
  const [templatesOpen, setTemplatesOpen] = useState(isWide);

  useEffect(() => {
    const mq = window.matchMedia("(min-width: 961px)");
    const onChange = (e: MediaQueryListEvent) => {
      setIsWide(e.matches);
      setTemplatesOpen(e.matches);
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  const profileKey = useMemo(() => JSON.stringify(profile), [profile]);
  useEffect(() => {
    setProfileDraft(JSON.parse(profileKey) as PersonalProfile);
  }, [profileKey]);
  useEffect(() => {
    setCodingLangDraft(settings.preferredCodingLang);
  }, [settings.preferredCodingLang]);

  const profileDirty = useMemo(
    () => JSON.stringify(profileDraft) !== profileKey,
    [profileDraft, profileKey],
  );

  const templates = settings.actionTemplates;
  const selected = settings.activeActionTemplate;
  const activeLabel = selected || "Freeform";
  const [draft, setDraft] = useState<ActionTemplate | null>(null);
  const [original, setOriginal] = useState("");
  const [confirm, setConfirm] = useState(false);
  const name = draft?.name.trim() ?? "";
  const instruction = draft?.instruction.trim() ?? "";
  const duplicate = templates.some((t) => t.name !== original && t.name.toLowerCase() === name.toLowerCase());
  const saving = busy === "settings";

  function edit(template?: ActionTemplate) {
    setTemplatesOpen(true);
    setDraft(template ?? { name: "", instruction: "" });
    setOriginal(template?.name ?? "");
    setConfirm(false);
  }

  async function save(remove: boolean) {
    const next = { name, instruction };
    const actionTemplates = remove
      ? templates.filter((t) => t.name !== original)
      : original
        ? templates.map((t) => (t.name === original ? next : t))
        : [...templates, next];
    const activeActionTemplate = remove ? (selected === original ? "" : selected) : name;
    if (await onPersistSettings({ actionTemplates, activeActionTemplate }, remove ? "Template removed." : "Template saved and selected.")) {
      setDraft(null);
    }
  }

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">AI Action</h1>
          <p className="view-sub">{settings.autoPaste
            ? <>Click where you want the reply, then press <kbd>{settings.hotkey}</kbd> to start and again to finish. If the cursor is unavailable, the reply will be copied when possible.</>
            : <>Auto-paste is off. Replies are copied when possible; if your clipboard changed, copy from history. Or <button type="button" className="btn-link" disabled={saving} onClick={() => void onPersistSettings({ autoPaste: true }, "Auto-paste enabled.")}>turn on auto-paste</button>.</>}
          </p>
        </div>
        {voice}
      </div>

      <div className="action-layout">
        <ActionHistory {...historyProps} />

        <aside className="action-tools" aria-label="AI Action templates and defaults">
          <details
            className="action-templates-collapse"
            open={isWide || templatesOpen}
            onToggle={(e) => {
              if (!isWide) setTemplatesOpen(e.currentTarget.open);
            }}
          >
            <summary className="action-templates-summary">
              <span>Templates</span>
              <span className="action-active-tag">{activeLabel}</span>
            </summary>

            <section className="template-band">
              <div className="template-head">
                <span className="settings-desc">Choose how AI uses your words.</span>
                <button type="button" className="btn-link" disabled={saving || !!draft} onClick={() => edit()}>
                  + New template
                </button>
              </div>
              <div className="panel-list">
                {draft ? (
                  <form
                    className="form-stack"
                    onSubmit={(e) => {
                      e.preventDefault();
                      if (!duplicate && name && instruction && !saving) void save(false);
                    }}
                  >
                    <label className="field">
                      <span className="field-label">Template name</span>
                      <input
                        className="input"
                        autoFocus
                        required
                        maxLength={48}
                        value={draft.name}
                        placeholder="Meeting summary"
                        onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                      />
                    </label>
                    {duplicate && <p role="alert" className="auth-err">Choose a different name.</p>}
                    <label className="field">
                      <span className="field-label">What should AI do with your words?</span>
                      <textarea
                        className="input note-textarea"
                        required
                        maxLength={2000}
                        rows={4}
                        value={draft.instruction}
                        placeholder="Summarise my points in three bullets, then list the next steps."
                        onChange={(e) => setDraft({ ...draft, instruction: e.target.value })}
                      />
                    </label>
                    <p className="meta-line">Selected instructions go to your AI service. Leave out passwords and API keys.</p>
                    <div className="actions-inline">
                      <button type="submit" className="btn btn--primary" disabled={!name || !instruction || duplicate || saving}>
                        Save &amp; use
                      </button>
                      <button type="button" className="btn" disabled={saving} onClick={() => setDraft(null)}>
                        Cancel
                      </button>
                      {original && (
                        <button
                          type="button"
                          className="btn btn--danger"
                          disabled={saving}
                          onClick={() => (confirm ? void save(true) : setConfirm(true))}
                        >
                          {confirm ? "Confirm removal" : "Remove"}
                        </button>
                      )}
                    </div>
                  </form>
                ) : (
                  [{ name: "", instruction: "Give a different instruction each time." }, ...templates].map((t) => (
                    <div className="template-option" key={t.name || "__freeform__"}>
                      <button
                        type="button"
                        className="template-choice"
                        aria-pressed={selected === t.name}
                        disabled={saving}
                        onClick={() => void onPersistSettings({ activeActionTemplate: t.name })}
                      >
                        <strong>{t.name || "Freeform"}</strong>
                        {selected === t.name && <span>{t.instruction}</span>}
                      </button>
                      {t.name && (
                        <button
                          type="button"
                          className="btn-soft"
                          disabled={saving}
                          onClick={() => edit(t)}
                          aria-label={"Edit " + t.name}
                        >
                          Edit
                        </button>
                      )}
                    </div>
                  ))
                )}
              </div>
            </section>
          </details>

          <details className="preferences-options action-defaults">
            <summary>Personal details &amp; code</summary>
            <section className="action-defaults-body" aria-label="Personal and coding defaults">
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
                      placeholder="Java, Python or TypeScript"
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
                    <span className="toggle-title">Auto-fill personal details</span>
                    <span className="toggle-sub">
                      Uses saved details only when explicitly requested. Recent AI Action context is used only for follow-ups.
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
                  <summary>Edit profile fields</summary>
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
                        placeholder="A short introduction for your messages"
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
          </details>
        </aside>
      </div>
    </>
  );
}
