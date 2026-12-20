// Description (read view, edited on demand), then Comments and History tabs.
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Comment } from "../bindings/Comment";
import type { TicketDetail } from "../bindings/TicketDetail";
import { confirmDialog } from "../components/Dialog";
import { RichEditor } from "../components/editor/RichEditor";
import { timeAgo } from "../lib/format";
import { setUnsaved } from "../lib/unsaved";
import { pageKeyBusy } from "../lib/keys";
import { matches } from "../lib/shortcuts";
import { useRecentChange } from "../store/live";
import { actorLabel } from "./TicketHistory";
import { invalidateData, queryClient, keys, useSettings } from "../store/queries";
import { toastError } from "../store/toast";
import { useUi } from "../store/ui";
import { HistoryList, useTicketHistory } from "./TicketHistory";
import { UserAvatar } from "../components/UserAvatar";

export function TicketBody({ d }: { d: TicketDetail }) {
  return (
    <>
      <Description d={d} />
      <Discussion d={d} />
    </>
  );
}

/** Runs `fn` when the shortcut `id` is pressed on the ticket page outside a text field. */
function usePageKey(id: string, fn: () => void, enabled = true) {
  const ref = useRef(fn);
  ref.current = fn;
  useEffect(() => {
    if (!enabled) return;
    const onKey = (e: KeyboardEvent) => {
      if (matches(e, id) && !pageKeyBusy(e)) {
        e.preventDefault();
        ref.current();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [id, enabled]);
}

/** Asks before throwing away typed text. */
async function discardOk(what: string): Promise<boolean> {
  return confirmDialog({
    title: `Discard your ${what}?`,
    body: "What you typed is not saved.",
    confirmLabel: "Discard",
    danger: true,
  });
}

/**
 * Description: formatted and read-only until Edit (button, E, or a
 * double-click). Editing has no autosave: Save (Ctrl+Enter) writes once,
 * Cancel (Esc) asks before dropping changes.
 */
function Description({ d }: { d: TicketDetail }) {
  const id = d.ticket.id;
  const saved = d.description_json;
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState<string | null>(saved);
  const [busy, setBusy] = useState(false);
  // The text editing started from. If the saved text moves away from it
  // (an agent or the CLI changed it), say so instead of losing either side.
  const [base, setBase] = useState<string | null>(saved);
  const [editorKey, setEditorKey] = useState(0);
  const changedElsewhere = editing && saved !== base;
  const who = useRecentChange(id);
  const dirty = editing && draft !== saved;

  const save = useCallback(async (): Promise<boolean> => {
    if (draft === saved) {
      setEditing(false);
      return true;
    }
    setBusy(true);
    try {
      await api.updateTicket(id, { description_json: draft });
      setEditing(false);
      setUnsaved(`desc-${id}`, null);
      void queryClient.invalidateQueries({ queryKey: keys.ticket(id) });
      void queryClient.invalidateQueries({ queryKey: ["activity"] });
      return true;
    } catch (e) {
      toastError(e);
      return false;
    } finally {
      setBusy(false);
    }
  }, [draft, saved, id]);

  const saveRef = useRef(save);
  saveRef.current = save;
  useEffect(() => {
    setUnsaved(`desc-${id}`, dirty ? { label: "description", save: () => saveRef.current() } : null);
  }, [dirty, id]);
  useEffect(() => () => setUnsaved(`desc-${id}`, null), [id]);

  function start() {
    setDraft(saved);
    setBase(saved);
    setEditing(true);
  }
  /** Changed elsewhere: drop my draft and edit the new text. */
  function reload() {
    setDraft(saved);
    setBase(saved);
    setEditorKey((k) => k + 1);
  }
  /** Changed elsewhere: keep my draft; saving writes it on top. */
  function keepMine() {
    setBase(saved);
  }
  async function cancel() {
    if (dirty && !(await discardOk("description changes"))) return;
    setEditing(false);
    setDraft(saved);
    setUnsaved(`desc-${id}`, null);
  }
  usePageKey("ticket.edit", start, !editing);

  return (
    <section style={{ display: "flex", flexDirection: "column", gap: 10 }} aria-label="Description">
      <div style={{ display: "flex", alignItems: "center", gap: 8, minHeight: 28 }}>
        <h2 className="section-label" style={{ flex: 1 }}>
          Description
        </h2>
        {editing ? (
          <>
            <span className="chip chip-accent">Editing</span>
            {dirty && (
              <span className="faint" style={{ fontSize: 12 }} role="status">
                Unsaved changes
              </span>
            )}
          </>
        ) : (
          <button type="button" className="btn btn-sm btn-ghost" title="Edit description" onClick={start}>
            Edit
          </button>
        )}
      </div>
      {editing ? (
        <div
          className="card desc-editing"
          style={{ overflow: "hidden" }}
          onKeyDown={(e) => {
            if (e.key === "Escape" && !document.querySelector("[role=dialog]")) {
              e.preventDefault();
              e.stopPropagation();
              void cancel();
            }
          }}
        >
          {changedElsewhere && (
            <div className="callout callout-warn changed-banner" role="alert">
              <span style={{ flex: 1 }}>
                <strong>Changed elsewhere.</strong>{" "}
                {who ? `${actorLabel(who.actor)} updated` : "Someone updated"} this description while you were editing.
              </span>
              <button type="button" className="btn btn-sm" onClick={reload} title="Discard my edits and load the new text">
                Reload
              </button>
              <button type="button" className="btn btn-sm btn-primary" onClick={keepMine} title="Keep my edits; Save writes them on top">
                Keep mine
              </button>
            </div>
          )}
          <RichEditor
            key={editorKey}
            ticketId={id}
            value={base}
            onChange={setDraft}
            onSubmit={() => {
              if (!changedElsewhere) void save();
            }}
            autoFocus
            label="Description"
            placeholder="Add a description. Paste or drop images anywhere."
          />
          <div className="desc-bar">
            <span className="faint" style={{ flex: 1, fontSize: 12 }}>
              Ctrl+Enter to save, Esc to cancel
            </span>
            <button type="button" className="btn btn-sm btn-ghost" title="Cancel (Esc)" onClick={() => void cancel()}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btn-sm btn-primary"
              title={changedElsewhere ? "Choose Reload or Keep mine first" : "Save"}
              disabled={busy || changedElsewhere}
              onClick={() => void save()}
            >
              Save
            </button>
          </div>
        </div>
      ) : saved ? (
        <div className="card desc-read" onDoubleClick={start} title="Double-click to edit">
          <RichEditor ticketId={id} value={saved} editable={false} label="Description" />
        </div>
      ) : (
        <button type="button" className="card desc-empty" onClick={start}>
          No description yet. Add one
        </button>
      )}
    </section>
  );
}

function Discussion({ d }: { d: TicketDetail }) {
  // A sync note links straight to History.
  const [tab, setTab] = useState<"comments" | "history">(() => {
    const ui = useUi.getState();
    if (ui.historyFor !== d.ticket.id) return "comments";
    ui.setHistoryFor(null);
    return "history";
  });
  usePageKey("ticket.history", () => setTab("history"), tab !== "history");
  const history = useTicketHistory(d.ticket.id).data;
  return (
    <section style={{ display: "flex", flexDirection: "column", gap: 12 }} aria-label="Discussion">
      <div className="tabs" role="tablist" aria-label="Discussion">
        <button
          type="button"
          role="tab"
          id="tab-comments"
          aria-controls="panel-comments"
          aria-selected={tab === "comments"}
          className={tab === "comments" ? "tab on" : "tab"}
          onClick={() => setTab("comments")}
        >
          Comments{" "}
          <span className="chip" style={{ height: 18 }}>
            {d.comments.length}
          </span>
        </button>
        <button
          type="button"
          role="tab"
          id="tab-history"
          aria-controls="panel-history"
          aria-selected={tab === "history"}
          className={tab === "history" ? "tab on" : "tab"}
          onClick={() => setTab("history")}
        >
          History{" "}
          {history && (
            <span className="chip" style={{ height: 18 }}>
              {history.length}
            </span>
          )}
        </button>
      </div>
      {tab === "history" ? (
        <div role="tabpanel" id="panel-history" aria-labelledby="tab-history">
          <HistoryList ticketId={d.ticket.id} />
        </div>
      ) : (
        <div role="tabpanel" id="panel-comments" aria-labelledby="tab-comments" className="stack-12">
          {d.comments.map((c) => (
            <CommentItem key={c.id} c={c} ticketId={d.ticket.id} />
          ))}
          <Composer ticketId={d.ticket.id} />
        </div>
      )}
    </section>
  );
}

function Avatar({ name, agent }: { name: string; agent?: boolean }) {
  // Your own comments carry your picture; agents keep their letter.
  if (!agent) return <UserAvatar name={name} large />;
  return (
    <span className="av av-lg" style={{ background: agent ? "var(--info)" : "var(--accent)" }} aria-hidden="true">
      {(name.trim()[0] ?? "?").toUpperCase()}
    </span>
  );
}

function CommentItem({ c, ticketId }: { c: Comment; ticketId: string }) {
  const me = useSettings().data?.display_name || "You";
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState<string | null>(c.body_json);
  const who = c.is_agent ? c.author : me;

  async function save() {
    if (!draft) return;
    try {
      await api.editComment(c.id, draft);
      setEditing(false);
      invalidateData();
    } catch (e) {
      toastError(e);
    }
  }

  async function remove() {
    const ok = await confirmDialog({
      title: "Delete this comment?",
      body: "It is removed from the task. It stays in older backups.",
      confirmLabel: "Delete comment",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteComment(c.id);
      invalidateData();
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <article className="comment" aria-label={`Comment by ${who}`}>
      <Avatar name={who} agent={c.is_agent} />
      <div className="comment-body">
        <div className="comment-meta">
          <strong style={{ fontWeight: 600 }}>{who}</strong>
          {c.is_agent && <span className="chip chip-line chip-xs">agent</span>}
          <span className="faint">
            · {timeAgo(c.created_at)}
            {c.edited_at != null && " · edited"}
          </span>
          <span style={{ flex: 1 }} />
          {!editing && !c.is_agent && (
            <span className="comment-actions">
              <button type="button" className="btn btn-ghost btn-sm" onClick={() => setEditing(true)}>
                Edit
              </button>
              <button type="button" className="btn btn-ghost btn-sm" onClick={() => void remove()}>
                Delete
              </button>
            </span>
          )}
        </div>
        {editing ? (
          <div className="composer">
            <RichEditor
              ticketId={ticketId}
              value={c.body_json}
              onChange={setDraft}
              onSubmit={() => void save()}
              compact
              autoFocus
              label="Edit comment"
            />
            <div className="composer-foot">
              <span className="faint" style={{ flex: 1, fontSize: 12 }}>
                Ctrl+Enter to save
              </span>
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                onClick={() => {
                  setEditing(false);
                  setDraft(c.body_json);
                }}
              >
                Cancel
              </button>
              <button type="button" className="btn btn-sm btn-dark" disabled={!draft} onClick={() => void save()}>
                Save
              </button>
            </div>
          </div>
        ) : (
          <RichEditor ticketId={ticketId} value={c.body_json} editable={false} compact label={`Comment by ${who}`} />
        )}
      </div>
    </article>
  );
}

/** "Add a comment" line; opens the editor on click or C. */
function Composer({ ticketId }: { ticketId: string }) {
  const me = useSettings().data?.display_name || "You";
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  usePageKey("ticket.comment", () => setOpen(true), !open);

  const submit = useCallback(async (): Promise<boolean> => {
    if (!draft) return true;
    setBusy(true);
    try {
      await api.addComment(ticketId, draft);
      setDraft(null);
      setOpen(false);
      invalidateData();
      return true;
    } catch (e) {
      toastError(e);
      return false;
    } finally {
      setBusy(false);
    }
  }, [draft, ticketId]);
  const submitRef = useRef(submit);
  submitRef.current = submit;
  useEffect(() => {
    setUnsaved(`comment-${ticketId}`, draft ? { label: "comment", save: () => submitRef.current() } : null);
  }, [draft, ticketId]);
  useEffect(() => () => setUnsaved(`comment-${ticketId}`, null), [ticketId]);

  async function cancel() {
    if (draft && !(await discardOk("comment"))) return;
    setDraft(null);
    setOpen(false);
  }

  return (
    <div className="comment">
      <Avatar name={me} />
      {open ? (
        <div
          className="composer"
          style={{ flex: 1 }}
          onKeyDown={(e) => {
            if (e.key === "Escape" && !document.querySelector("[role=dialog]")) {
              e.preventDefault();
              void cancel();
            }
          }}
        >
          <RichEditor
            ticketId={ticketId}
            value={null}
            onChange={setDraft}
            onSubmit={() => void submit()}
            compact
            autoFocus
            label="Add a comment"
            placeholder="Add a comment"
          />
          <div className="composer-foot">
            <span className="faint" style={{ flex: 1, fontSize: 12 }}>
              Ctrl+Enter to send, Esc to cancel
            </span>
            <button type="button" className="btn btn-sm btn-ghost" onClick={() => void cancel()}>
              Cancel
            </button>
            <button type="button" className="btn btn-sm btn-dark" title="Send" disabled={!draft || busy} onClick={() => void submit()}>
              Comment
            </button>
          </div>
        </div>
      ) : (
        <button type="button" className="composer-line" onClick={() => setOpen(true)} title="Add a comment">
          <span style={{ flex: 1 }}>Add a comment</span>
        </button>
      )}
    </div>
  );
}
