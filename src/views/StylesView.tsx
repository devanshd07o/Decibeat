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
  onDelete: (id: number) => void;
}) {
  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Tones</h1>
          <p className="view-sub">
            Choose how your writing sounds in each app.
          </p>
        </div>
      </div>

      <div className="timeline">
        {styles.map((st) => (
          <div key={st.id} className="list-row">
            <div className="list-main">
              <p className="list-title">{st.name}</p>
              <details className="preferences-options">
                <summary>Apps and writing instructions</summary>
                <p className="meta-line">{st.appKeywords}</p>
                <p className="list-sub">{st.instruction}</p>
              </details>
            </div>
            <div className="actions-inline">
              <Switch
                checked={st.enabled}
                label={`Toggle ${st.name}`}
                onToggle={() => onToggle(st)}
              />
              <button
                type="button"
                className="btn btn--ghost"
                aria-label={`Delete ${st.name}`}
                onClick={() => onDelete(st.id)}
              >
                <XIcon />
              </button>
            </div>
          </div>
        ))}
      </div>

      <div className="sheet-card form-stack">
        <h2 className="section-title">New tone</h2>
        <div className="two-col">
          <label className="field">
            <span className="field-label">Tone name</span>
            <input
              type="text"
              className="input"
              value={styleName}
              onChange={(e) => onNameChange(e.target.value)}
              placeholder="e.g. Client Support"
            />
          </label>
          <label className="field">
            <span className="field-label">App names, separated by commas</span>
            <input
              type="text"
              className="input"
              value={styleKeywords}
              onChange={(e) => onKeywordsChange(e.target.value)}
              placeholder="e.g. zendesk, intercom, freshdesk"
            />
          </label>
        </div>
        <label className="field">
          <span className="field-label">How should it sound?</span>
          <textarea
            className="textarea"
            value={styleInstruction}
            onChange={(e) => onInstructionChange(e.target.value)}
            placeholder="For example, keep replies short and friendly."
          />
        </label>
        <div className="actions-inline">
          <button
            type="button"
            className="btn btn--primary"
            disabled={
              !styleName.trim() ||
              !styleKeywords.trim() ||
              !styleInstruction.trim()
            }
            onClick={onAdd}
          >
            <PlusIcon />
            Add tone
          </button>
        </div>
      </div>
    </>
  );
}
