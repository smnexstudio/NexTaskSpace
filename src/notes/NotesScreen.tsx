// Notes panel (design GNotes): all five notes, editable in place, with
// whether each is on the desktop; archived notes below, kept for 90 days.
import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { api } from "../api";
import type { Note } from "../bindings/Note";
import { confirmDialog } from "../components/Dialog";
import { EmptyState } from "../components/EmptyState";
import { Icon } from "../components/Icon";
import { useNav } from "../store/nav";
import { keys, queryClient, useNotes } from "../store/queries";
import { toastError, useToasts } from "../store/toast";
import { NoteView, type NoteActions } from "./NoteView";

export const MAX_NOTES = 5;

/** The note to scroll to and type in once the panel shows it (New note,
 * Ctrl+Alt+N). Notes stay in the panel until Show on desktop. */
export const useNoteFocus = create<{ id: string | null }>(() => ({ id: null }));
export const focusNote = (id: string | null) => useNoteFocus.setState({ id });

const dayMonth = (ms: number) => new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short" });

async function run<T>(p: Promise<T>): Promise<T | undefined> {
  try {
    const r = await p;
    void queryClient.invalidateQueries({ queryKey: keys.notes });
    return r;
  } catch (e) {
    toastError(e);
    return undefined;
  }
}

function actionsFor(n: Note): NoteActions {
  return {
    patch: (p) =>
      run(api.updateNote(n.id, p)).then((saved) => {
        if (saved) queryClient.setQueryData<Note[]>(keys.notes, (all) => all?.map((x) => (x.id === n.id ? saved : x)));
      }),
    archive: () => void run(api.archiveNote(n.id)),
    remove: () => void run(api.deleteNote(n.id)).then(() => useToasts.getState().push("info", "Note deleted")),
  };
}

export function NotesScreen() {
  const notes = useNotes().data;
  const go = useNav((s) => s.go);
  const live = (notes ?? []).filter((n) => n.archived_at === null);
  const archived = (notes ?? []).filter((n) => n.archived_at !== null);
  const full = live.length >= MAX_NOTES;
  const focusId = useNoteFocus((s) => s.id);
  // One note per click: a second click while the first is saving does nothing.
  const [creating, setCreating] = useState(false);
  const creatingRef = useRef(false);
  async function newNote() {
    if (creatingRef.current) return;
    creatingRef.current = true;
    setCreating(true);
    try {
      const n = await run(api.createNote());
      if (n) focusNote(n.id);
    } finally {
      creatingRef.current = false;
      setCreating(false);
    }
  }

  useEffect(() => {
    if (!focusId) return;
    const cell = document.querySelector<HTMLElement>(`[data-note-id="${focusId}"]`);
    if (!cell) return; // not listed yet: runs again when the list refreshes
    cell.scrollIntoView?.({ block: "nearest" });
    cell.querySelector<HTMLElement>("textarea, input:not([type=checkbox])")?.focus();
    focusNote(null);
  }, [focusId, notes]);

  async function archiveOldest() {
    const oldest = [...live].sort((a, b) => a.updated_at - b.updated_at)[0];
    if (!oldest) return;
    const ok = await confirmDialog({
      title: `Archive “${oldest.title || "Untitled note"}”?`,
      body: "It leaves the desktop and is kept for 90 days. You can restore it when there is room.",
      confirmLabel: "Archive note",
    });
    if (ok) await run(api.archiveNote(oldest.id));
  }

  return (
    <div className="page">
      <div className="page-head notes-head">
        <div>
          <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
            <h1 className="page-title">Notes</h1>
            {notes && (
              <span className={full ? "chip chip-warn" : "chip"}>
                {live.length} of {MAX_NOTES} used
              </span>
            )}
          </div>
          <p className="muted" style={{ margin: "4px 0 0", fontSize: 13 }}>
            Quick notes and checklists. They stay here until you choose Show on desktop. They are not tasks and have no keys.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button type="button" className="btn btn-sm" disabled={!live.some((n) => n.visible)} onClick={() => void run(api.hideAllNotes())}>
            Hide all
          </button>
          <button type="button" className="btn btn-sm" disabled={!live.some((n) => !n.visible)} onClick={() => void run(api.showAllNotes())}>
            Show all on desktop
          </button>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            disabled={full || creating}
            title={full ? "Archive or delete a note first" : "New note"}
            onClick={() => void newNote()}
          >
            <Icon name="plus" small />
            New note
          </button>
        </div>
      </div>

      {full && (
        <div className="callout callout-warn notes-full" role="status">
          <p>You have 5 notes. Archive or delete one to add another. Archived notes are kept and can be restored when there is room.</p>
          <button type="button" className="btn btn-sm" onClick={() => void archiveOldest()}>
            Archive the oldest
          </button>
        </div>
      )}

      {notes && live.length === 0 && (
        <section className="card">
          <EmptyState icon="note" title="No notes yet">
            Notes are for things that are not tasks: reminders, ideas, a short checklist. They stay here until you choose
            Show on desktop. Use New note, or the New note shortcut from any app.
          </EmptyState>
        </section>
      )}

      <div className="notes-grid">
        {live.map((n) => (
          <div key={n.id} className="notes-cell" data-note-id={n.id}>
            <NoteView note={n} actions={actionsFor(n)} />
            <div className="notes-cellbar">
              <span className={n.visible ? "chip chip-ok" : "chip"}>{n.visible ? "On desktop" : "Hidden"}</span>
              {n.pinned && <span className="chip">Pinned</span>}
              <span style={{ flex: 1 }} />
              <button
                type="button"
                className={n.visible ? "btn btn-sm btn-ghost" : "btn btn-sm"}
                aria-label={`${n.visible ? "Hide" : "Show"} ${n.title || "note"} ${n.visible ? "from" : "on"} the desktop`}
                onClick={() => void run(api.updateNote(n.id, { visible: !n.visible }))}
              >
                {n.visible ? "Hide" : "Show on desktop"}
              </button>
            </div>
          </div>
        ))}
      </div>

      {archived.length > 0 && (
        <section className="card" aria-labelledby="notes-archived" style={{ overflow: "hidden" }}>
          <div className="row" style={{ borderTop: 0 }}>
            <h2 id="notes-archived" className="card-title" style={{ flex: 1 }}>
              Archived
            </h2>
            <span className="muted" style={{ fontSize: 12 }}>
              {archived.length} {archived.length === 1 ? "note" : "notes"}. Kept for 90 days, then removed.
            </span>
          </div>
          {archived.map((n) => (
            <div key={n.id} className="row notes-archived-row">
              <span className="dot" style={{ background: n.color, border: "1px solid var(--line-strong)" }} aria-hidden="true" />
              <span style={{ flex: 1, fontSize: 13, minWidth: 0 }}>{n.title || n.body.split("\n")[0] || n.items[0]?.text || "Untitled note"}</span>
              <span className="muted" style={{ fontSize: 12 }}>
                Archived {dayMonth(n.archived_at ?? 0)}
              </span>
              <button
                type="button"
                className="btn btn-sm"
                disabled={full}
                title={full ? "Archive or delete a note first" : undefined}
                onClick={() => void run(api.restoreNote(n.id))}
              >
                Restore
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label={`Delete ${n.title || "note"}`}
                onClick={() => void run(api.deleteNote(n.id))}
              >
                <Icon name="trash" small />
              </button>
            </div>
          ))}
        </section>
      )}
      <p className="faint" style={{ fontSize: 12 }}>
        Tip: the tray icon also has New note, Show all notes and Hide all notes.{" "}
        <button type="button" className="link-btn" onClick={() => go({ name: "today" })}>
          Back to Today
        </button>
      </p>
    </div>
  );
}
