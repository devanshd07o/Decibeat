import { useState } from "react";
import { PlusIcon, XIcon } from "../components/Icons";
import { Switch } from "../components/Switch";
import type { AppStyleProfile } from "../types";

export function StylesView({
  styles,
  styleName,
  styleKeywords,
  styleInstruction,
  onNameChange,
  onKeywordsChange,
  onInstructionChange,
  onAdd,
  onToggle,
  onUpdate,
  onDelete,
}: {
  styles: AppStyleProfile[];
  styleName: string;
  styleKeywords: string;
  styleInstruction: string;
  onNameChange: (val: string) => void;
  onKeywordsChange: (val: string) => void;
  onInstructionChange: (val: string) => void;
  onAdd: () => void;
  onToggle: (st: AppStyleProfile) => void;
  onUpdate: (st: AppStyleProfile) => Promise<void>;
  onDelete: (id: number) => void;
}) {
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [editing, setEditing] = useState<AppStyleProfile | null>(null);

  const startEdit = (st: AppStyleProfile) => {
    setExpandedId(st.id);
    setEditing({ ...st });
  };

  const saveEdit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!editing || !editing.name.trim() || !editing.appKeywords.trim() || !editing.instruction.trim()) return;
    await onUpdate({
      ...editing,
      name: editing.name.trim(),
      appKeywords: editing.appKeywords.trim(),
      instruction: editing.instruction.trim(),
    });
    setEditing(null);
  };

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Writing Style</h1>
          <p className="view-sub">
            Adjust how Decibeat writes in specific apps. Checks the active window title (first match wins).
          </p>
        </div>
        <span className="count-pill tabular">{styles.length} style{styles.length === 1 ? "" : "s"}</span>
      </div>

      {styles.length === 0 ? (
        <div className="empty-inline">
          <p className="empty-state">No writing styles yet. Add one below for WhatsApp, Gmail, or VS Code.</p>
        </div>
      ) : (
        <div className="timeline-ledger" aria-label="Writing styles">
          {styles.map((st) => {
            const isOpen = expandedId === st.id;
            const isEditing = editing?.id === st.id;
            return (
              <div key={st.id} className="ledger-row style-row">
                <div className="note-main">
                  <div className="style-head-line">
                    <strong className="list-title">{st.name}</strong>
                    <span className="meta-line">{st.appKeywords}</span>
                  </div>
                  {!isOpen && <p className="style-short">{st.instruction}</p>}
                  {isOpen && isEditing && editing && (
                    <form className="form-stack style-edit-form" onSubmit={(e) => void saveEdit(e)}>
                      <div className="two-col">
                        <label className="field">
                          <span className="field-label">Style name</span>
                          <input
                            type="text"
                            className="input"
                            value={editing.name}
                            onChange={(e) => setEditing({ ...editing, name: e.target.value })}
                          />
                        </label>
                        <label className="field">
                          <span className="field-label">Matched apps</span>
                          <input
                            type="text"
                            className="input"
                            value={editing.appKeywords}
                            onChange={(e) => setEditing({ ...editing, appKeywords: e.target.value })}
                          />
                        </label>
                      </div>
                      <label className="field">
                        <span className="field-label">Instructions</span>
                        <textarea
                          className="textarea"
                          value={editing.instruction}
                          onChange={(e) => setEditing({ ...editing, instruction: e.target.value })}
                        />
                      </label>
                      <div className="actions-inline">
                        <button
                          type="submit"
                          className="btn btn--primary"
                          disabled={!editing.name.trim() || !editing.appKeywords.trim() || !editing.instruction.trim()}
                        >
                          Save changes
                        </button>
                        <button type="button" className="btn" onClick={() => setEditing(null)}>Cancel</button>
                      </div>
                    </form>
                  )}
                  {isOpen && !isEditing && (
                    <p className="list-sub style-full-instruction">{st.instruction}</p>
                  )}
                  <div className="note-actions-row">
                    <button
                      type="button"
                      className="btn-link"
                      aria-expanded={isOpen}
                      onClick={() => {
                        if (isOpen) {
                          setExpandedId(null);
                          setEditing(null);
                        } else {
                          setExpandedId(st.id);
                        }
                      }}
                    >
                      {isOpen ? "Hide details" : "Instructions"}
                    </button>
                    {!isEditing && (
                      <button type="button" className="btn-link" onClick={() => startEdit(st)}>
                        Edit
                      </button>
                    )}
                    <button
                      type="button"
                      className="btn-link btn-link--danger"
                      aria-label={`Remove ${st.name}`}
                      onClick={() => onDelete(st.id)}
                    >
                      <XIcon />
                      Remove
                    </button>
                  </div>
                </div>
                <div className="style-toggle-wrap">
                  <Switch
                    checked={st.enabled}
                    label={`Toggle ${st.name}`}
                    onToggle={() => onToggle(st)}
                  />
                  <span className="meta-line">{st.enabled ? "On" : "Off"}</span>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <details className="preferences-options tool-add-collapse">
        <summary>+ New writing style</summary>
        <div className="form-stack tool-add-body">
          <div className="two-col">
            <label className="field">
              <span className="field-label">Style name</span>
              <input
                type="text"
                className="input"
                value={styleName}
                onChange={(e) => onNameChange(e.target.value)}
                placeholder="Customer support"
              />
            </label>
            <label className="field">
              <span className="field-label">App names (comma-separated)</span>
              <input
                type="text"
                className="input"
                value={styleKeywords}
                onChange={(e) => onKeywordsChange(e.target.value)}
                placeholder="Zendesk, Gmail, Outlook"
              />
            </label>
          </div>
          <label className="field">
            <span className="field-label">How should it sound?</span>
            <textarea
              className="textarea"
              value={styleInstruction}
              onChange={(e) => onInstructionChange(e.target.value)}
              placeholder="Keep replies short, polite, and clear."
            />
          </label>
          <div className="actions-inline">
            <button
              type="button"
              className="btn btn--primary"
              disabled={!styleName.trim() || !styleKeywords.trim() || !styleInstruction.trim()}
              onClick={onAdd}
            >
              <PlusIcon />
              Save style
            </button>
          </div>
        </div>
      </details>
    </>
  );
}
