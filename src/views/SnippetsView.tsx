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
            Short spoken triggers replaced instantly in Rust before pasting — zero
            extra AI latency.
          </p>
        </div>
      </div>

      <div className="sheet-card form-stack">
        <div className="two-col">
          <label className="field">
            <span className="field-label">Trigger phrase</span>
            <input
              type="text"
              className="input"
              value={trigger}
              onChange={(e) => onTriggerChange(e.target.value)}
              placeholder="e.g. mera email"
            />
          </label>
          <label className="field">
            <span className="field-label">Replacement text</span>
            <input
              type="text"
              className="input"
              value={expansion}
              onChange={(e) => onExpansionChange(e.target.value)}
              placeholder="e.g. name@company.com"
            />
          </label>
        </div>
        <div className="actions-inline">
          <button
            type="button"
            className="btn btn--primary"
            disabled={!trigger.trim() || !expansion.trim()}
            onClick={onAdd}
          >
            <PlusIcon />
            Add Snippet
          </button>
        </div>
      </div>

      <div className="timeline">
        {snippets.length === 0 ? (
          <p className="empty-state">
            No snippets yet. Create one like “mera address” or “meeting link” to
            paste long phrases effortlessly.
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
