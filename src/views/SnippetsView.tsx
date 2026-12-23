import { PlusIcon, XIcon } from "../components/Icons";
import type { SnippetRule } from "../types";

export function SnippetsView({
  snippets,
  trigger,
  expansion,
  onTriggerChange,
  onExpansionChange,
  onAdd,
  onDelete,
}: {
  snippets: SnippetRule[];
  trigger: string;
  expansion: string;
  onTriggerChange: (val: string) => void;
  onExpansionChange: (val: string) => void;
  onAdd: () => void;
  onDelete: (id: number) => void;
}) {
  const canSave = Boolean(trigger.trim() && expansion.trim());

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Saved Phrases</h1>
          <p className="view-sub">
            Map short spoken phrases to full text locally after dictation.
          </p>
        </div>
        <span className="count-pill tabular">{snippets.length} saved</span>
      </div>

      <form
        className="snippet-form-strip"
        onSubmit={(e) => {
          e.preventDefault();
          if (canSave) onAdd();
        }}
      >
        <label className="field">
          <span className="field-label">What you say</span>
          <input
            type="text"
            className="input"
            value={trigger}
            onChange={(e) => onTriggerChange(e.target.value)}
            placeholder="my email"
          />
        </label>
        <span className="snippet-arrow" aria-hidden="true">→</span>
        <label className="field">
          <span className="field-label">What Decibeat types</span>
          <input
            type="text"
            className="input"
            value={expansion}
            onChange={(e) => onExpansionChange(e.target.value)}
            placeholder="name@example.com"
          />
        </label>
        <button type="submit" className="btn btn--primary snippet-save-btn" disabled={!canSave}>
          <PlusIcon />
          Save phrase
        </button>
      </form>

      <details className="preferences-options tool-help-collapse">
        <summary>How matching works</summary>
        <p className="helper-note">
          <strong>Spoken phrases</strong> (like <code>my email</code>) expand whole-phrase matches locally after dictation.{" "}
          <strong>Slash triggers</strong> (like <code>/linkedin</code>) work in both Dictate and AI Action — exact speech runs offline with zero AI call.
        </p>
      </details>

      {snippets.length === 0 ? (
        <div className="empty-inline">
          <p className="empty-state">No saved phrases yet. Add one above to reuse emails, links, or sign-offs.</p>
        </div>
      ) : (
        <div className="timeline-ledger" aria-label="Saved phrase mappings">
          {snippets.map((snip) => (
            <div key={snip.id} className="ledger-row snippet-row">
              <div className="snippet-map">
                <strong className="snippet-trigger">{snip.trigger}</strong>
                <span className="snippet-arrow-inline" aria-hidden="true">→</span>
                <span className="snippet-expansion">{snip.expansion}</span>
              </div>
              <button
                type="button"
                className="btn-link btn-link--danger"
                aria-label={`Delete ${snip.trigger}`}
                onClick={() => onDelete(snip.id)}
              >
                <XIcon />
                Delete
              </button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
