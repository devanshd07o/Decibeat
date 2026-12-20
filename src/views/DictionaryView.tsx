import { useMemo } from "react";
import { PlusIcon, SearchIcon, XIcon } from "../components/Icons";

export function DictionaryView({
  words,
  dictInput,
  dictFilter,
  busy,
  onInputChange,
  onFilterChange,
  onAdd,
  onRemove,
}: {
  words: string[];
  dictInput: string;
  dictFilter: string;
  busy: string | null;
  onInputChange: (val: string) => void;
  onFilterChange: (val: string) => void;
  onAdd: () => void;
  onRemove: (word: string) => void;
}) {
  const filtered = useMemo(() => {
    const q = dictFilter.trim().toLowerCase();
    if (!q) return words;
    return words.filter((w) => w.toLowerCase().includes(q));
  }, [words, dictFilter]);

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Lexicon</h1>
          <p className="view-sub">
            Teach Decibeat how to spell names and words you use often.
          </p>
        </div>
      </div>

      <div className="sheet-card form-stack">
        <div className="input-row">
          <input
            type="text"
            className="input"
            value={dictInput}
            onChange={(e) => onInputChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") onAdd();
            }}
            placeholder="Add words, separated by commas"
          />
          <button
            type="button"
            className="btn btn--primary"
            disabled={!dictInput.trim() || busy === "settings"}
            onClick={onAdd}
          >
            <PlusIcon />
            Add words
          </button>
        </div>

        {words.length > 6 && (
          <div className="search-wrap">
            <span className="search-icon">
              <SearchIcon />
            </span>
            <input
              type="search"
              className="search-input"
              value={dictFilter}
              onChange={(e) => onFilterChange(e.target.value)}
              placeholder="Filter saved words…"
            />
          </div>
        )}
      </div>

      {filtered.length === 0 ? (
        <div className="timeline">
          <p className="empty-state">
            {words.length ? "No matching words." : "Try adding your name or company."}
          </p>
        </div>
      ) : (
        <div className="word-grid">
          {filtered.map((word) => (
            <div key={word} className="word-cell">
              <span>{word}</span>
              <button
                type="button"
                className="btn btn--ghost"
                aria-label={`Remove ${word}`}
                onClick={() => onRemove(word)}
              >
                <XIcon />
              </button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
