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
          <h1 className="view-title">Dictionary</h1>
          <p className="view-sub">
            Teach Decibeat how to spell names, terms, and brands you say often.
          </p>
        </div>
        <span className="count-pill tabular">{words.length} saved</span>
      </div>

      <div className="tool-bar-strip">
        <label className="sr-only" htmlFor="dict-add-input">Words to remember (comma-separated)</label>
        <input
          id="dict-add-input"
          type="text"
          className="input"
          value={dictInput}
          onChange={(e) => onInputChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && dictInput.trim()) onAdd();
          }}
          placeholder="Add one or more words, comma-separated (e.g. Decibeat, Bengaluru)"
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
        <div className="tool-filter-row">
          <div className="search-wrap">
            <span className="search-icon">
              <SearchIcon />
            </span>
            <input
              type="search"
              className="search-input"
              aria-label="Filter saved words"
              value={dictFilter}
              onChange={(e) => onFilterChange(e.target.value)}
              placeholder="Filter saved words…"
            />
          </div>
          {dictFilter.trim() && (
            <span className="meta-line tabular">Showing {filtered.length} of {words.length}</span>
          )}
        </div>
      )}

      {filtered.length === 0 ? (
        <div className="empty-inline">
          <p className="empty-state">
            {words.length
              ? "No matching words."
              : "No custom words yet. Add your name, product names, or local places separated by commas."}
          </p>
        </div>
      ) : (
        <ul className="word-grid" aria-label="Saved dictionary words">
          {filtered.map((word) => (
            <li key={word} className="word-cell">
              <span>{word}</span>
              <button
                type="button"
                className="btn-link btn-remove-word"
                aria-label={`Remove ${word}`}
                onClick={() => onRemove(word)}
              >
                <XIcon />
                <span className="sr-only">Remove</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
