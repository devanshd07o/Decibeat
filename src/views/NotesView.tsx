import { useMemo, useRef, useState } from "react";
import { dateBucket, formatClock } from "../lib/format";
import type { ResearchNote } from "../types";

export function NotesView({
  notes,
  voice,
  busy,
  enhanceNotes,
  onToggleEnhance,
  onSaveNote,
  onTogglePin,
  onDeleteNote,
  onCopy,
}: {
  notes: ResearchNote[];
  voice: React.ReactNode;
  busy: boolean;
  enhanceNotes: boolean;
  onToggleEnhance: (next: boolean) => void;
  onSaveNote: (id: number | null, title: string, body: string, tags: string[], pinned: boolean) => Promise<boolean>;
  onTogglePin: (id: number) => void;
  onDeleteNote: (id: number) => void;
  onCopy: (text: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [editingId, setEditingId] = useState<number | null>(null);
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [tagsRaw, setTagsRaw] = useState("");
  const [pinned, setPinned] = useState(false);
  const [deleteId, setDeleteId] = useState<number | null>(null);
  const confirmation = useRef<HTMLDialogElement>(null);
  const pending = notes.find(note => note.id === deleteId);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = notes.filter((n) => {
      if (!q) return true;
      return (
        n.title.toLowerCase().includes(q) ||
        n.body.toLowerCase().includes(q) ||
        n.tags.some((t) => t.toLowerCase().includes(q))
      );
    });
    return [...list].sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.timestampMs - a.timestampMs);
  }, [notes, query]);

  const grouped = useMemo(() => {
    const map = new Map<string, ResearchNote[]>();
    for (const item of filtered) {
      const bucket = item.pinned ? "Pinned" : dateBucket(item.timestampMs);
      const arr = map.get(bucket) ?? [];
      arr.push(item);
      map.set(bucket, arr);
    }
    return [...map.entries()];
  }, [filtered]);

  function resetForm() {
    setEditingId(null);
    setTitle("");
    setBody("");
    setTagsRaw("");
    setPinned(false);
    setOptionsOpen(false);
  }

  function startEdit(note: ResearchNote) {
    setEditingId(note.id);
    setTitle(note.title);
    setBody(note.body);
    setTagsRaw(note.tags.join(", "));
    setPinned(note.pinned);
    setOptionsOpen(true);
    document.getElementById("note-body")?.focus();
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (!body.trim()) return;
    const tags = tagsRaw
      .split(",")
      .map((t) => t.trim())
      .filter(Boolean);
    if (await onSaveNote(editingId, title, body, tags, pinned)) resetForm();
  }

  return (
    <>
      <div className="view-head">
        <div>
          <h1 className="view-title">Quick Notes</h1>
          <p className="view-sub">Record a voice thought or type a quick note below.</p>
        </div>
        {voice}
      </div>

      <form className="composer-strip" onSubmit={submit}>
        <div className="composer-top">
          <div className="note-mode-toggle" role="group" aria-label="Voice note saving style">
            <button
              type="button"
              className={!enhanceNotes ? "note-mode-btn note-mode-btn--active" : "note-mode-btn"}
              aria-pressed={!enhanceNotes}
              disabled={busy}
              onClick={() => onToggleEnhance(false)}
            >
              As spoken
            </button>
            <button
              type="button"
              className={enhanceNotes ? "note-mode-btn note-mode-btn--active" : "note-mode-btn"}
              aria-pressed={enhanceNotes}
              disabled={busy}
              onClick={() => onToggleEnhance(true)}
            >
              Enhanced
            </button>
          </div>
          <span className="meta-line">
            {enhanceNotes
              ? "Cleans wording into points; keeps your original words."
              : "Saves exact spoken words with no AI rewrite."}
          </span>
        </div>

        <label className="field" htmlFor="note-body">
          <span className="sr-only">{editingId ? "Edit note content" : "New note"}</span>
          <textarea
            id="note-body"
            className="input note-textarea"
            rows={3}
            placeholder={editingId ? "Update your note…" : "Type a thought or paste some text…"}
            value={body}
            onChange={(e) => setBody(e.target.value)}
          />
        </label>

        <div className="composer-foot">
          <div className="actions-inline">
            <button
              type="button"
              className="btn-link"
              aria-expanded={optionsOpen}
              onClick={() => setOptionsOpen((v) => !v)}
            >
              {optionsOpen ? "Hide title & tags" : "+ Title, tags & pin"}
            </button>
            {editingId && (
              <button type="button" className="btn-link" onClick={resetForm}>
                Cancel edit
              </button>
            )}
          </div>
          <button type="submit" className="btn btn--primary" disabled={busy || !body.trim()}>
            {editingId ? "Update note" : "Save note"}
          </button>
        </div>

        {optionsOpen && (
          <div className="composer-options">
            <label className="field" htmlFor="note-title">
              <span className="field-label">Title (optional)</span>
              <input
                id="note-title"
                className="input"
                placeholder="Short label"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
              />
            </label>
            <label className="field" htmlFor="note-tags">
              <span className="field-label">Tags (comma-separated)</span>
              <input
                id="note-tags"
                className="input"
                placeholder="meeting, idea, follow-up"
                value={tagsRaw}
                onChange={(e) => setTagsRaw(e.target.value)}
              />
            </label>
            <button
              type="button"
              className={pinned ? "btn-soft btn-soft--active" : "btn-soft"}
              aria-pressed={pinned}
              onClick={() => setPinned((p) => !p)}
            >
              {pinned ? "Pinned (keeps)" : "Pin note"}
            </button>
          </div>
        )}
      </form>

      <section className="notes-saved" aria-label="Saved notes">
        <div className="notes-saved-head">
          <div>
            <h2 className="settings-heading">Saved notes <span className="count-pill tabular">{notes.length}</span></h2>
            <p className="meta-line">Unpinned notes expire after 30 days. Pin a note to keep it. Above 250 notes, the oldest unpinned notes go first.</p>
          </div>
          <input
            type="search"
            className="input notes-search"
            aria-label="Search saved notes"
            placeholder="Search notes…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>

        {grouped.length === 0 ? (
          <div className="empty-inline">
            <p className="empty-state">{query ? "No matching notes." : "Your first note will appear here."}</p>
          </div>
        ) : (
          grouped.map(([bucket, items]) => (
            <div key={bucket} className="ledger-group">
              <h3 className="group-label">{bucket}</h3>
              <div className="timeline-ledger">
                {items.map((note) => {
                  const hasOriginal = !!note.rawBody && note.rawBody.trim() !== note.body.trim();
                  const isExpanded = expandedId === note.id;
                  return (
                    <article key={note.id} className="ledger-row">
                      <div className="note-main">
                        <div className="note-meta">
                          <strong>{note.title || "Untitled note"}</strong>
                          <span className="tabular">· {formatClock(note.timestampMs)}</span>
                          <span className="note-retention">{note.pinned ? "Pinned · No expiry" :
                            "Expires " + new Date(note.timestampMs + 30 * 86400000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" })}</span>
                          {hasOriginal && <span className="mini-tag mini-tag--accent">Enhanced</span>}
                          {note.tags.map((t) => (
                            <span key={t} className="mini-tag">{t}</span>
                          ))}
                        </div>
                        <p className={isExpanded ? "note-text" : "note-text entry-preview"}>{note.body}</p>
                        {isExpanded && hasOriginal && (
                          <div className="entry-block entry-block--raw">
                            <span className="entry-label">Original spoken text</span>
                            <p className="note-raw">{note.rawBody}</p>
                          </div>
                        )}
                        <div className="note-actions-row">
                          <button
                            type="button"
                            className="btn-link"
                            aria-expanded={isExpanded}
                            onClick={() => setExpandedId(isExpanded ? null : note.id)}
                          >
                            {isExpanded ? "Collapse" : hasOriginal ? "Expand · Original" : "Expand"}
                          </button>
                          <button type="button" className="btn-link" onClick={() => onCopy(note.body)}>Copy</button>
                          <button type="button" className="btn-link" onClick={() => startEdit(note)}>Edit</button>
                          <button type="button" className="btn-link" onClick={() => onTogglePin(note.id)}>
                            {note.pinned ? "Unpin" : "Pin"}
                          </button>
                          <button type="button" className="btn-link btn-link--danger" disabled={busy} onClick={() => {
                            setDeleteId(note.id);
                            confirmation.current?.showModal();
                          }}>
                            Delete
                          </button>
                        </div>
                      </div>
                    </article>
                  );
                })}
              </div>
            </div>
          ))
        )}
      </section>
      <dialog ref={confirmation} className="account-dialog note-delete" aria-labelledby="delete-title"
        aria-describedby="delete-description" onClose={() => setDeleteId(null)}>
        <h2 id="delete-title">Delete this note?</h2>
        <strong>{pending?.title || "Untitled note"}</strong>
        <p id="delete-description">This removes the note from this PC immediately. You can’t undo it.</p>
        <div className="actions-inline">
          <button type="button" className="btn-soft" onClick={() => confirmation.current?.close()}>Cancel</button>
          <button type="button" className="btn btn--danger" disabled={busy || !pending} onClick={() => {
            if (!pending) return;
            confirmation.current?.close();
            if (editingId === pending.id) resetForm();
            onDeleteNote(pending.id);
          }}>Delete note</button>
        </div>
      </dialog>
    </>
  );
}
