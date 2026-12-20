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
  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Macros</h1>
          <p className="view-sub">
            Say a phrase or local <code>/command</code> to expand offline with zero AI calls.
          </p>
        </div>
      </div>

      <div className="sheet-card form-stack">
        <div className="two-col">
          <label className="field">
            <span className="field-label">What you say</span>
            <input
              type="text"
              className="input"
              value={trigger}
              onChange={(e) => onTriggerChange(e.target.value)}
              placeholder="e.g. my email or /linkedin"
            />
          </label>
          <label className="field">
            <span className="field-label">What Decibeat types</span>
            <input
              type="text"
              className="input"
              value={expansion}
              onChange={(e) => onExpansionChange(e.target.value)}
              placeholder="e.g. https://linkedin.com/in/your-name"
            />
          </label>
        </div>
        <p className="helper-note">
          Triggers starting with <code>/</code> expand locally without an API call. Unknown commands leave a clean <code>[COMMAND]</code> placeholder.
        </p>
        <div className="actions-inline">
          <button
            type="button"
            className="btn btn--primary"
            disabled={!trigger.trim() || !expansion.trim()}
            onClick={onAdd}
          >
            <PlusIcon />
            Add macro
          </button>
        </div>
      </div>

      <div className="timeline">
        {snippets.length === 0 ? (
          <p className="empty-state">
            Try “my email” or “/linkedin” for instant offline expansion.
          </p>
        ) : (
          snippets.map((snip) => (
            <div key={snip.id} className="list-row">
              <div className="list-main">
                <p className="list-title">{snip.trigger}</p>
                <p className="list-sub">{snip.expansion}</p>
              </div>
              <button
                type="button"
                className="btn btn--ghost"
                onClick={() => onDelete(snip.id)}
              >
                <XIcon />
                Delete
              </button>
            </div>
          ))
        )}
      </div>
    </>
  );
}
