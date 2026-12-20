// Settings › Keyboard shortcuts (design GNoteMenuShortcutsExport, part 2).
// Opens read-only. Edit lets you pick a shortcut (Change), press its new
// keys, and Save changes at the top next to Cancel and Reset all. Keys
// already used by another shortcut block Save until one changes, or you
// swap them. Esc, Enter, Tab and arrow keys in lists stay as they are.
// In a Linux Wayland session the two "from any app" shortcuts can't work,
// so they say so and can't be changed.
import { useEffect, useMemo, useState } from "react";
import { Icon } from "../components/Icon";
import {
  DEFAULTS,
  FIXED,
  SHORTCUTS,
  clashWith,
  defOf,
  eventCombo,
  keyParts,
  keysText,
  refuse,
  useKeys,
  type ShortcutDef,
} from "../lib/shortcuts";
import { useAppInfo, useSettings, useUpdateSettings } from "../store/queries";
import { toastError, useToasts } from "../store/toast";

function Keys({ combo }: { combo: string }) {
  if (!combo) return <span className="faint keys-none">No shortcut</span>;
  return (
    <span className="keys-kbds">
      {keyParts(combo).map((p, i) => (
        <kbd key={i} className="kbd">
          {p}
        </kbd>
      ))}
    </span>
  );
}

function labelOf(id: string): string {
  return defOf(id)?.label ?? id;
}

export function KeysTab() {
  const settings = useSettings().data;
  const noGlobal = useAppInfo().data?.global_shortcuts === false;
  const saved = useKeys((s) => s.keys);
  const setRecording = useKeys((s) => s.setRecording);
  const update = useUpdateSettings();
  const push = useToasts((s) => s.push);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState<Record<string, string>>(saved);
  const [recordingId, setRecordingId] = useState<string | null>(null);
  const [error, setError] = useState<{ id: string; text: string } | null>(null);
  const [query, setQuery] = useState("");

  const changed = SHORTCUTS.filter((s) => (draft[s.id] ?? "") !== (saved[s.id] ?? "")).map((s) => s.id);
  const clashes = SHORTCUTS.map((s) => s.id).filter((id) => clashWith(draft, id));
  const blocked = clashes.length > 0;

  // Waiting for keys: take the next key press before anything else sees it.
  useEffect(() => {
    if (!recordingId) return;
    setRecording(true);
    const def = defOf(recordingId);
    function onKey(e: KeyboardEvent) {
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
      const combo = eventCombo(e);
      if (!combo || !recordingId) return;
      if (combo === "Escape") {
        setRecordingId(null);
        setError(null);
        return;
      }
      if (combo === "Backspace") {
        if (def?.os) {
          setError({ id: recordingId, text: "This one needs a shortcut. Press new keys, or Esc to stop." });
          return;
        }
        setDraft((d) => ({ ...d, [recordingId]: "" }));
        setRecordingId(null);
        setError(null);
        return;
      }
      const why = refuse(recordingId, combo);
      if (why) {
        setError({ id: recordingId, text: `${keysText(combo)}: ${why}.` });
        return;
      }
      setDraft((d) => ({ ...d, [recordingId]: combo }));
      setRecordingId(null);
      setError(null);
    }
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      setRecording(false);
    };
  }, [recordingId, setRecording]);

  // Leaving the tab mid-recording must not leave shortcuts switched off.
  useEffect(() => () => setRecording(false), [setRecording]);

  function startEdit() {
    setDraft(saved);
    setEditing(true);
  }

  function cancel() {
    setRecordingId(null);
    setError(null);
    setDraft(saved);
    setEditing(false);
  }

  function undo(id: string) {
    setRecordingId(null);
    setError(null);
    setDraft((d) => ({ ...d, [id]: saved[id] ?? "" }));
  }

  function swap(id: string, other: string) {
    // The other shortcut takes the keys this one had before.
    setDraft((d) => ({ ...d, [other]: saved[id] ?? "" }));
  }

  function save() {
    if (!settings || blocked || changed.length === 0) return;
    const shortcuts: Record<string, string> = {};
    for (const s of SHORTCUTS) {
      if (!s.os && (draft[s.id] ?? "") !== s.keys) shortcuts[s.id] = draft[s.id] ?? "";
    }
    update.mutate(
      {
        shortcuts,
        ...(draft.capture !== saved.capture ? { quick_capture_shortcut: draft.capture } : {}),
        ...(draft.note !== saved.note ? { note_shortcut: draft.note } : {}),
      },
      {
        onSuccess: () => {
          push("info", `${changed.length} shortcut${changed.length === 1 ? "" : "s"} saved`);
          setEditing(false);
        },
        onError: toastError,
      },
    );
  }

  const shown = editing ? draft : saved;
  const q = query.trim().toLowerCase();
  const visible = (s: ShortcutDef) =>
    !q || `${s.label} ${s.group} ${s.find ?? ""} ${keysText(shown[s.id] ?? "")}`.toLowerCase().includes(q);
  const groups = useMemo(() => [...new Set(SHORTCUTS.map((s) => s.group))], []);
  const fixed = FIXED.filter((f) => !q || `${f.label} ${keysText(f.keys)} fixed`.toLowerCase().includes(q));
  const nothing = !SHORTCUTS.some(visible) && fixed.length === 0;

  return (
    <div className="keys-tab">
      <div className="keys-toolbar">
        <label className="keys-search">
          <Icon name="search" small />
          <input
            className="keys-search-input"
            type="search"
            placeholder="Find a shortcut"
            aria-label="Find a shortcut"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        {editing ? (
          <>
            <span className="muted keys-status" role="status" aria-live="polite">
              {blocked
                ? "Fix the clash to save"
                : changed.length === 0
                  ? "No changes yet"
                  : `${changed.length} change${changed.length === 1 ? "" : "s"} not saved`}
            </span>
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              title="Put every shortcut back to its default"
              onClick={() => {
                setRecordingId(null);
                setError(null);
                setDraft({ ...DEFAULTS });
              }}
            >
              Reset all
            </button>
            <button type="button" className="btn btn-sm" onClick={cancel}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btn-sm btn-primary"
              disabled={blocked || changed.length === 0 || update.isPending}
              title={blocked ? "Two shortcuts use the same keys" : undefined}
              onClick={save}
            >
              {update.isPending ? "Saving…" : "Save changes"}
            </button>
          </>
        ) : (
          <button type="button" className="btn btn-sm btn-primary" onClick={startEdit}>
            Edit
          </button>
        )}
      </div>

      <section className="card keys-card" aria-label="Keyboard shortcuts">
        {groups.map((g) => {
          const rows = SHORTCUTS.filter((s) => s.group === g && visible(s));
          if (rows.length === 0) return null;
          return (
            <div key={g} role="group" aria-label={g}>
              <div className="keys-group">{g}</div>
              {noGlobal && rows.some((s) => s.os) && (
                <div className="keys-note" role="note">
                  These can't be used here. On Linux with Wayland, apps can't take keys pressed in other apps. Quick capture and New note are still in the tray icon's menu.
                </div>
              )}
              {rows.map((s) => {
                const keys = shown[s.id] ?? "";
                const isChanged = editing && keys !== (saved[s.id] ?? "");
                const rec = recordingId === s.id;
                const other = editing ? clashWith(draft, s.id) : null;
                const err = error?.id === s.id ? error.text : null;
                const off = noGlobal && !!s.os;
                return (
                  <div key={s.id}>
                    <div className={rec ? "keys-row rec" : off ? "keys-row fixed" : "keys-row"} data-shortcut={s.id}>
                      <div className="keys-what">
                        {isChanged && <span className="keys-changed" aria-hidden="true" />}
                        {s.label}
                        {rec ? (
                          <div className="keys-hint" id={`keys-hint-${s.id}`}>
                            Selected. Press the new keys
                          </div>
                        ) : (
                          isChanged && <div className="keys-hint">Changed from {keysText(saved[s.id] ?? "") || "no shortcut"}</div>
                        )}
                      </div>
                      {rec ? (
                        <span className="keys-rec" aria-live="polite">
                          {err ?? "Press keys"}
                          <span className="faint"> · Esc stops{s.os ? "" : " · Backspace clears"}</span>
                        </span>
                      ) : off ? (
                        <span className="faint keys-none">Can't be used here</span>
                      ) : (
                        <Keys combo={keys} />
                      )}
                      <span className="keys-act">
                        {editing &&
                          !off &&
                          (isChanged || rec ? (
                            <button type="button" className="btn btn-sm btn-ghost" aria-label={`Undo ${s.label}`} onClick={() => undo(s.id)}>
                              Undo
                            </button>
                          ) : (
                            <button
                              type="button"
                              className="btn btn-sm btn-ghost"
                              aria-label={`Change ${s.label}`}
                              onClick={() => {
                                setError(null);
                                setRecordingId(s.id);
                              }}
                            >
                              Change
                            </button>
                          ))}
                      </span>
                    </div>
                    {other && isChanged && (
                      <div className="keys-clash" role="alert">
                        <span>
                          {keysText(keys)} is already “{labelOf(other)}”. Save is blocked until one of them changes.
                        </span>
                        <button type="button" className="btn btn-sm" onClick={() => swap(s.id, other)}>
                          Swap them
                        </button>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          );
        })}
        {fixed.length > 0 && (
          <div role="group" aria-label="Can't be changed">
            <div className="keys-group">Can't be changed</div>
            {fixed.map((f) => (
              <div key={f.keys} className="keys-row fixed">
                <div className="keys-what">
                  {f.label}
                  <div className="keys-hint">{f.group === "Editor" ? "In the editor" : "Everywhere"}</div>
                </div>
                <Keys combo={f.keys} />
                <span className="keys-act" />
              </div>
            ))}
          </div>
        )}
        {nothing && <div className="keys-empty muted">No shortcut matches “{query}”.</div>}
      </section>
    </div>
  );
}
