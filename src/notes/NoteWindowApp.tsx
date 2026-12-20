// A sticky note's own desktop window: frameless, dragged by its top bar.
// Hiding, archiving, deleting or making a ticket closes the window (the
// app closes it once the note changes).
import { useEffect, useState } from "react";
import { api } from "../api";
import type { Note } from "../bindings/Note";
import { toApiError } from "../api";
import { NoteView } from "./NoteView";

export function NoteWindowApp({ id }: { id: string }) {
  const [note, setNote] = useState<Note | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void api.getNote(id).then(setNote, (e) => setError(toApiError(e).message));
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void import("@tauri-apps/api/event")
      .then(({ listen }) => listen<Note>("note-updated", (e) => setNote(e.payload)))
      .then((u) => (cancelled ? u() : (unlisten = u)))
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [id]);

  const run = (p: Promise<unknown>) =>
    void p.catch((e) => {
      setError(toApiError(e).message);
      window.setTimeout(() => setError(null), 4000);
    });

  if (!note) return error ? <div className="note-window-error">{error}</div> : null;
  return (
    <>
      <NoteView
        note={note}
        inWindow
        actions={{
          patch: (p) => run(api.updateNote(id, p).then(setNote)),
          archive: () => run(api.archiveNote(id)),
          remove: () => run(api.deleteNote(id)),
        }}
      />
      {error && (
        <div className="note-window-error" role="alert">
          {error}
        </div>
      )}
    </>
  );
}
