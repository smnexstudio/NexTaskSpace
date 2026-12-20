// One sticky note (design GNote): a coloured top bar with the kind, pin,
// options and hide buttons; a title; text or a checklist. Used both in the
// note's own desktop window and in the Notes panel. Edits save on a short
// delay and when focus leaves. Options (···) fill the note as a sheet
// (design GNoteMenuShortcutsExport), so nothing scrolls or is cut off in a
// small window.
import { useEffect, useRef, useState } from "react";
import type { ChecklistItem } from "../bindings/ChecklistItem";
import type { Note } from "../bindings/Note";
import type { NotePatch } from "../bindings/NotePatch";
import { ColorSwatches } from "../components/ColorSwatches";
import { Icon } from "../components/Icon";
import { timeAgo } from "../lib/format";
import { NOTE_COLORS, luminance, noteVars } from "./colors";

const SAVE_MS = 500;

export type NoteActions = {
  patch: (p: NotePatch) => Promise<unknown> | void;
  archive: () => void;
  remove: () => void;
};

/** Done items sink below open ones, keeping their order. */
function sink(items: ChecklistItem[]): ChecklistItem[] {
  return [...items.filter((i) => !i.done), ...items.filter((i) => i.done)];
}

export function NoteView({ note, actions, inWindow }: { note: Note; actions: NoteActions; inWindow?: boolean }) {
  const [title, setTitle] = useState(note.title);
  const [body, setBody] = useState(note.body);
  const [items, setItems] = useState(note.items);
  const [menu, setMenu] = useState(false);
  const sheetRef = useRef<HTMLDivElement>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const pending = useRef<NotePatch>({});
  const timer = useRef<number | undefined>(undefined);
  const focusItem = useRef<number | null>(null);
  const itemRefs = useRef<(HTMLInputElement | null)[]>([]);

  // Take changes made elsewhere, unless this note is being typed in.
  useEffect(() => {
    if (root.current?.contains(document.activeElement)) return;
    setTitle(note.title);
    setBody(note.body);
    setItems(note.items);
  }, [note.updated_at, note.title, note.body, note.items]);

  useEffect(() => {
    if (focusItem.current !== null) {
      itemRefs.current[focusItem.current]?.focus();
      focusItem.current = null;
    }
  });

  function flush() {
    window.clearTimeout(timer.current);
    const p = pending.current;
    pending.current = {};
    if (Object.keys(p).length) void actions.patch(p);
  }
  function queue(p: NotePatch, now = false) {
    pending.current = { ...pending.current, ...p };
    window.clearTimeout(timer.current);
    if (now) flush();
    else timer.current = window.setTimeout(flush, SAVE_MS);
  }
  useEffect(() => () => flush(), []); // eslint-disable-line react-hooks/exhaustive-deps

  function setList(next: ChecklistItem[], now = false) {
    setItems(next);
    queue({ items: next }, now);
  }

  // Options: focus the first control; close on Escape or a click elsewhere.
  useEffect(() => {
    if (!menu) return;
    sheetRef.current?.querySelector<HTMLElement>("button")?.focus();
    const onDown = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest(".note-sheet, .note-menu-btn")) setMenu(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setMenu(false);
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
      setConfirmDelete(false);
    };
  }, [menu]);

  const isList = note.kind === "checklist";
  const done = items.filter((i) => i.done).length;
  const archived = note.archived_at !== null;
  const dragProps = inWindow ? { "data-tauri-drag-region": true } : {};

  return (
    <div
      ref={root}
      className={["sticky-note", note.pinned ? "pinned" : "", inWindow ? "note-in-window" : "", menu ? "with-sheet" : ""].join(" ")}
      style={noteVars(note.color)}
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) flush();
      }}
      aria-label={note.title || "Note"}
      role="group"
    >
      <div className="note-top" {...dragProps}>
        <span className="note-kind" {...dragProps}>
          <span className="note-dot" aria-hidden="true" />
          {menu ? "Options" : isList ? "Checklist" : "Text"}
        </span>
        <span className="note-actions">
          {!archived && !menu && (
            <button
              type="button"
              className={note.pinned ? "note-btn on" : "note-btn"}
              aria-label="Keep above other windows"
              aria-pressed={note.pinned}
              title={note.pinned ? "Pinned above every window" : "Pin above every window"}
              onClick={() => void actions.patch({ pinned: !note.pinned })}
            >
              <Icon name="pin" small />
            </button>
          )}
          <button
            type="button"
            className={menu ? "note-btn note-menu-btn on" : "note-btn note-menu-btn"}
            aria-label={menu ? "Close options" : "Note options"}
            aria-expanded={menu}
            aria-controls={`note-sheet-${note.id}`}
            title={menu ? "Close options (Esc)" : "Type, colour, archive or delete"}
            onClick={() => {
              if (!menu) flush();
              setMenu(!menu);
            }}
          >
            <Icon name={menu ? "close" : "more"} small />
          </button>
          {inWindow && !menu && (
            <button
              type="button"
              className="note-btn"
              aria-label="Hide note"
              title="Hide from the desktop. It stays in the Notes panel."
              onClick={() => {
                flush();
                void actions.patch({ visible: false });
              }}
            >
              <Icon name="close" small />
            </button>
          )}
        </span>
      </div>

      <div className="note-body">
        <input
          className="note-title"
          aria-label="Note title"
          placeholder="Title"
          maxLength={80}
          value={title}
          onChange={(e) => {
            setTitle(e.target.value);
            queue({ title: e.target.value });
          }}
        />
        {isList ? (
          <ul className="note-list">
            {items.map((it, i) => (
              <li key={i} className={it.done ? "ni done" : "ni"}>
                <input
                  type="checkbox"
                  checked={it.done}
                  aria-label={`Done: ${it.text || "empty item"}`}
                  onChange={() => setList(sink(items.map((x, j) => (j === i ? { ...x, done: !x.done } : x))), true)}
                />
                <input
                  ref={(el) => {
                    itemRefs.current[i] = el;
                  }}
                  className="ni-text"
                  aria-label={`Item ${i + 1}`}
                  maxLength={200}
                  value={it.text}
                  onChange={(e) => setList(items.map((x, j) => (j === i ? { ...x, text: e.target.value } : x)))}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      if (items.length >= 50) return;
                      const next = [...items.slice(0, i + 1), { text: "", done: false }, ...items.slice(i + 1)];
                      focusItem.current = i + 1;
                      setList(next);
                    } else if (e.key === "Backspace" && it.text === "") {
                      e.preventDefault();
                      focusItem.current = Math.max(0, i - 1);
                      setList(items.filter((_, j) => j !== i));
                    }
                  }}
                />
              </li>
            ))}
            {items.length < 50 && (
              <li>
                <button
                  type="button"
                  className="ni ni-add"
                  onClick={() => {
                    focusItem.current = items.filter((x) => !x.done).length;
                    setList(sink([...items, { text: "", done: false }]));
                  }}
                >
                  <span aria-hidden="true">+</span>
                  Add item
                </button>
              </li>
            )}
          </ul>
        ) : (
          <textarea
            className="note-text"
            aria-label="Note text"
            placeholder="Write something…"
            maxLength={5000}
            value={body}
            onChange={(e) => {
              setBody(e.target.value);
              queue({ body: e.target.value });
            }}
          />
        )}
      </div>

      <div className="note-foot" {...dragProps}>
        <span>
          {isList ? `${done} of ${items.length} done` : `Edited ${timeAgo(note.updated_at).toLowerCase()}`}
        </span>
        {/* Where the note is shows in the Notes panel, not on the note. */}
        <span>{archived ? "Archived" : note.pinned ? "Pinned" : ""}</span>
      </div>

      {menu && (
        <div
          ref={sheetRef}
          id={`note-sheet-${note.id}`}
          className="note-sheet"
          role="region"
          aria-label="Note options"
        >
          <div>
            <div className="note-sheet-label" id={`note-type-${note.id}`}>
              Type
            </div>
            <div className="note-seg" role="radiogroup" aria-labelledby={`note-type-${note.id}`}>
              {(["text", "checklist"] as const).map((k) => (
                <button
                  key={k}
                  type="button"
                  role="radio"
                  aria-checked={note.kind === k}
                  className={note.kind === k ? "on" : ""}
                  onClick={() => note.kind !== k && void actions.patch({ kind: k })}
                >
                  {k === "text" ? "Text" : "Checklist"}
                </button>
              ))}
            </div>
          </div>
          <div>
            <div className="note-sheet-label">Colour</div>
            <div className="note-sw">
              <ColorSwatches
                name={`note-color-${note.id}`}
                colors={NOTE_COLORS}
                value={note.color}
                label="Note colour"
                preview={(c) => (
                  <span style={{ ...noteVars(c), background: "var(--note-bg)", color: "var(--note-ink)", border: "1px solid var(--note-border)", borderRadius: 8, padding: "8px 10px", flex: 1 }}>
                    Text on this colour is {luminance(c) < 0.3 ? "light" : "dark"}
                  </span>
                )}
                onChange={(c) => void actions.patch({ color: c })}
              />
            </div>
          </div>
          <div className="note-acts">
            {confirmDelete ? (
              <>
                <button type="button" className="note-act" onClick={() => setConfirmDelete(false)}>
                  Keep
                </button>
                <button
                  type="button"
                  className="note-act bad confirm"
                  style={{ flex: 2 }}
                  onClick={() => {
                    setMenu(false);
                    actions.remove();
                  }}
                >
                  Delete this note
                </button>
              </>
            ) : (
              <>
                {!archived && (
                  <button
                    type="button"
                    className="note-act"
                    title="Archive: kept for 90 days in the Notes panel"
                    onClick={() => {
                      setMenu(false);
                      actions.archive();
                    }}
                  >
                    <Icon name="archive" />
                    Archive
                  </button>
                )}
                <button
                  type="button"
                  className="note-act bad"
                  title="Delete the note"
                  onClick={() => setConfirmDelete(true)}
                >
                  <Icon name="trash" />
                  Delete
                </button>
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
