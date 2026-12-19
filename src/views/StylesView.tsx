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
            Decibeat inspects the active window title when dictation starts and
            automatically applies the matching tone and formatting rule.
          </p>
        </div>
      </div>

      <div className="timeline">
        {styles.map((st) => (
          <div key={st.id} className="list-row">
            <div className="list-main">
              <p className="list-title">{st.name}</p>
              <p className="meta-line">Matches: {st.appKeywords}</p>
              <p className="list-sub">{st.instruction}</p>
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
        <h2 className="section-title">New Style Profile</h2>
        <div className="two-col">
          <label className="field">
            <span className="field-label">Profile name</span>
            <input
              type="text"
              className="input"
              value={styleName}
              onChange={(e) => onNameChange(e.target.value)}
              placeholder="e.g. Client Support"
            />
          </label>
          <label className="field">
            <span className="field-label">Window keywords (comma-separated)</span>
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
          <span className="field-label">Tone &amp; formatting instruction</span>
          <textarea
            className="textarea"
            value={styleInstruction}
            onChange={(e) => onInstructionChange(e.target.value)}
            placeholder="Describe how text should be shaped for these apps…"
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
            Add Style
          </button>
        </div>
      </div>
    </>
  );
}
