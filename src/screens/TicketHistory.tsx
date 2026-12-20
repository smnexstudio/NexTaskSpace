// The ticket's History tab: every change with what it was before and after,
// grouped by day. Fields show old → new; description and comment edits show
// the lines or words that changed, with Compare for side by side. Filters:
// All, Fields, Description, Comments, Files, and who made the change. The
// newest change of each field, comment and the description has Undo; a
// deleted comment has Restore. An edit that sync replaced with one made on
// another device at about the same time is marked, with Use this version.
import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import type { TicketEvent } from "../bindings/TicketEvent";
import { Modal } from "../components/Dialog";
import { pageKeyBusy } from "../lib/keys";
import { matches } from "../lib/shortcuts";
import { sideBySide, unifiedLines, wordDiff } from "../lib/textDiff";
import { invalidateData } from "../store/queries";
import { toastError } from "../store/toast";

export const historyKey = (ticketId: string) => ["activity", "history", ticketId] as const;

export function useTicketHistory(ticketId: string) {
  return useQuery({ queryKey: historyKey(ticketId), queryFn: () => api.ticketHistory(ticketId) });
}

/** "user" → "You", "agent:Claude" → "Claude", "cli" → "CLI". */
export function actorLabel(actor: string): string {
  if (actor === "user" || actor === "me") return "You";
  if (actor.startsWith("agent:")) return actor.slice(6);
  if (actor === "cli") return "CLI";
  return "NexTaskSpace";
}

function actorChip(actor: string): string {
  if (actor.startsWith("agent:")) return "chip chip-info chip-xs";
  if (actor === "cli") return "chip chip-accent chip-xs";
  return "chip chip-line chip-xs";
}

function dayStart(x: Date): number {
  return new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
}

function dayLabel(ms: number, now = new Date()): string {
  const d = new Date(ms);
  const days = Math.round((dayStart(now) - dayStart(d)) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  return d.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", year: d.getFullYear() === now.getFullYear() ? undefined : "numeric" });
}

function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
}

export type HistoryShow = "all" | "fields" | "description" | "comments" | "files";

const SHOW: [HistoryShow, string][] = [
  ["all", "All"],
  ["fields", "Fields"],
  ["description", "Description"],
  ["comments", "Comments"],
  ["files", "Files"],
];

export function kindOf(field: string): Exclude<HistoryShow, "all"> {
  if (field === "description") return "description";
  if (field === "comment" || field === "comment_edit" || field === "comment_delete") return "comments";
  if (field === "attachment") return "files";
  return "fields";
}

/** Text as lines, blank lines left out. */
function lines(text: string | null): string[] {
  return (text ?? "").split("\n").filter((l) => l.trim() !== "");
}

/** One card: a description or comment or file change, or the field
 *  changes one edit made together. Newest event first. */
type Card = { id: string; kind: Exclude<HistoryShow, "all">; events: TicketEvent[] };

function cardsOf(events: TicketEvent[]): Card[] {
  const out: Card[] = [];
  for (const e of events) {
    const kind = kindOf(e.field);
    const last = out[out.length - 1];
    const lead = last?.events[0];
    if (
      kind === "fields" &&
      last?.kind === "fields" &&
      lead &&
      lead.batch_id === e.batch_id &&
      lead.actor === e.actor &&
      !lead.undone_of === !e.undone_of &&
      !last.events.some((x) => x.field === e.field)
    ) {
      last.events.push(e);
    } else {
      out.push({ id: e.id, kind, events: [e] });
    }
  }
  return out;
}

function Old({ t }: { t: string | null }) {
  return t === null ? <span className="faint">none</span> : <del className="hd-del">{t}</del>;
}

function New({ t }: { t: string | null }) {
  return t === null ? <span className="faint">none</span> : <ins className="hd-ins">{t}</ins>;
}

function split(t: string | null): string[] {
  return t ? t.split(", ") : [];
}

/** One field change as "Label old → new" (or its own wording). */
function FieldChange({ e }: { e: TicketEvent }) {
  switch (e.field) {
    case "created":
    case "imported":
      return (
        <>
          <strong>{e.field === "created" ? "Created" : "Imported"}</strong>
          {e.new_text && <span className="muted">{e.new_text}</span>}
        </>
      );
    case "deleted":
      return <strong>{e.new_text === "No" ? "Restored" : "Deleted"}</strong>;
    case "archived":
      return <strong>{e.new_text === "History" ? "Closed to History" : "Taken out of History"}</strong>;
    case "today": {
      const on = e.new_text !== null;
      const date = on ? e.new_text : e.old_text;
      const sameDay = date !== null && dayStart(new Date(`${date}T00:00:00`)) === dayStart(new Date(e.at));
      return (
        <>
          <strong>{on ? "Added to Today" : "Taken off Today"}</strong>
          {!sameDay && date && <span className="muted">{new Date(`${date}T00:00:00`).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" })}</span>}
        </>
      );
    }
    case "labels": {
      const before = split(e.old_text);
      const after = split(e.new_text);
      const added = after.filter((l) => !before.includes(l));
      const removed = before.filter((l) => !after.includes(l));
      return (
        <>
          <strong>Labels</strong>
          <span className="hd-values">
            {added.map((l) => (
              <ins key={`+${l}`} className="hd-ins">
                + {l}
              </ins>
            ))}
            {removed.map((l) => (
              <del key={`-${l}`} className="hd-del">
                − {l}
              </del>
            ))}
            {added.length + removed.length === 0 && <span className="faint">changed</span>}
          </span>
        </>
      );
    }
    default:
      return (
        <>
          <strong>{e.field_label}</strong>
          <span className="hd-values">
            <Old t={e.old_text} /> <span aria-label="changed to">→</span> <New t={e.new_text} />
          </span>
        </>
      );
  }
}

function cardTitle(c: Card): string {
  const e = c.events[0];
  switch (e.field) {
    case "description":
      if (!e.old_body) return "Description added";
      if (!e.new_body) return "Description cleared";
      return "Description edited";
    case "comment":
      return "Comment added";
    case "comment_edit":
      return "Comment edited";
    case "comment_delete":
      return e.undone_of ? "Comment restored" : "Comment deleted";
    case "attachment":
      return e.new_text !== null ? "File added" : "File removed";
    default:
      return "";
  }
}

/** "2 lines changed, 1 added" for a description card. */
function lineSummary(e: TicketEvent): string {
  const rows = sideBySide(lines(e.old_body), lines(e.new_body));
  const n = (k: string) => rows.filter((r) => r.kind === k).length;
  const parts = [
    [n("changed"), "changed"],
    [n("added"), "added"],
    [n("removed"), "removed"],
  ].filter(([c]) => Number(c) > 0);
  return parts.map(([c, w], i) => (i === 0 ? `${c} ${c === 1 ? "line" : "lines"} ${w}` : `${c} ${w}`)).join(", ");
}

const MAX_LINES = 12;

function LineDiff({ e }: { e: TicketEvent }) {
  const rows = unifiedLines(lines(e.old_body), lines(e.new_body));
  const shown = rows.slice(0, MAX_LINES);
  return (
    <div className="hd-lines" aria-label="Lines that changed">
      {shown.map((r, i) =>
        r.kind === "gap" ? (
          <div key={i} className="hd-line hd-gap" aria-hidden="true">
            ⋯
          </div>
        ) : (
          <div key={i} className={`hd-line hd-line-${r.kind}`}>
            <span aria-hidden="true">{r.kind === "del" ? "− " : r.kind === "ins" ? "+ " : "  "}</span>
            {r.kind === "del" && <span className="sr-only">Removed: </span>}
            {r.kind === "ins" && <span className="sr-only">Added: </span>}
            {r.text}
          </div>
        ),
      )}
      {rows.length > MAX_LINES && <div className="hd-line hd-gap">{rows.length - MAX_LINES} more lines in Compare</div>}
    </div>
  );
}

function WordDiffText({ e }: { e: TicketEvent }) {
  const parts = wordDiff(e.old_body ?? "", e.new_body ?? "");
  return (
    <div className="hd-text">
      {parts.map((p, i) =>
        p.kind === "same" ? (
          <span key={i}>{p.text}</span>
        ) : p.kind === "del" ? (
          <del key={i} className="hd-del">
            {p.text}
          </del>
        ) : (
          <ins key={i} className="hd-ins">
            {p.text}
          </ins>
        ),
      )}
    </div>
  );
}

function CardBody({ c }: { c: Card }) {
  const e = c.events[0];
  switch (e.field) {
    case "description":
      return <LineDiff e={e} />;
    case "comment":
      return e.new_body ? <div className="hd-text hd-clamp">{e.new_body}</div> : null;
    case "comment_edit":
      return <WordDiffText e={e} />;
    case "comment_delete":
      return e.undone_of ? (
        <div className="hd-text hd-clamp">{e.new_body}</div>
      ) : (
        <div className="hd-text hd-clamp hd-struck">{e.old_body}</div>
      );
    default:
      return null;
  }
}

export function HistoryList({ ticketId }: { ticketId: string }) {
  const q = useTicketHistory(ticketId);
  const [show, setShow] = useState<HistoryShow>("all");
  const [actor, setActor] = useState("all");
  const [compare, setCompare] = useState<TicketEvent | null>(null);
  const [busy, setBusy] = useState(false);
  const events = useMemo(() => q.data ?? [], [q.data]);

  const actors = useMemo(() => [...new Set(events.map((e) => e.actor))].sort(), [events]);
  const shown = events.filter((e) => (show === "all" || kindOf(e.field) === show) && (actor === "all" || e.actor === actor));
  const cards = cardsOf(shown);
  const latestUndo = cards.find((c) => c.events.some((e) => e.can_undo));

  async function useVersion(c: Card) {
    if (busy) return;
    setBusy(true);
    try {
      for (const e of c.events) if (e.lost) await api.restoreTicketEvent(e.id);
    } catch (err) {
      toastError(err);
    } finally {
      invalidateData();
      setBusy(false);
    }
  }

  async function undo(c: Card) {
    if (busy) return;
    setBusy(true);
    try {
      for (const e of c.events) if (e.can_undo) await api.undoTicketEvent(e.id);
    } catch (err) {
      toastError(err);
    } finally {
      invalidateData();
      setBusy(false);
    }
  }

  // U undoes the newest change shown.
  useEffect(() => {
    function onKey(k: KeyboardEvent) {
      if (pageKeyBusy(k)) return;
      if (matches(k, "ticket.undo") && latestUndo) {
        k.preventDefault();
        void undo(latestUndo);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!q.data) return null;
  if (events.length === 0) return <p className="note">No changes yet.</p>;

  const days: { label: string; cards: Card[] }[] = [];
  for (const c of cards) {
    const label = dayLabel(c.events[0].at);
    const last = days[days.length - 1];
    if (last?.label === label) last.cards.push(c);
    else days.push({ label, cards: [c] });
  }

  return (
    <div className="stack-12">
      <div className="filters hd-filters">
        <div className="seg" role="group" aria-label="Show">
          {SHOW.map(([id, label]) => (
            <button key={id} type="button" className={show === id ? "on" : undefined} aria-pressed={show === id} onClick={() => setShow(id)}>
              {label}
            </button>
          ))}
        </div>
        <label className="hd-by">
          Changed by
          <select className="filter-select" value={actor} onChange={(e) => setActor(e.target.value)}>
            <option value="all">Everyone</option>
            {actors.map((a) => (
              <option key={a} value={a}>
                {actorLabel(a)}
              </option>
            ))}
          </select>
        </label>
      </div>
      {cards.length === 0 && <p className="note">No changes match these filters.</p>}
      {days.map((d) => (
        <section key={d.label} aria-label={d.label} className="hd-day">
          <h3 className="history-day">{d.label}</h3>
          <ol className="hd-list">
            {d.cards.map((c) => {
              const e = c.events[0];
              const title = cardTitle(c);
              const undone = c.events.every((x) => x.undone);
              const canUndo = c.events.some((x) => x.can_undo);
              const lost = c.events.some((x) => x.lost);
              const restore = e.field === "comment_delete" && !e.undone_of;
              const comparable = (e.field === "description" || e.field === "comment_edit") && (e.old_body || e.new_body);
              return (
                <li key={c.id} className={`hd-card${undone ? " is-undone" : ""}${lost ? " is-lost" : ""}${c.kind === "fields" || e.field === "attachment" ? " hd-card-row" : ""}`} data-field={e.field}>
                  <div className="hd-head">
                    {e.undone_of && <span className="chip chip-line chip-xs">Undo</span>}
                    {title ? <strong>{title}</strong> : null}
                    {c.kind === "fields" &&
                      c.events.map((x, i) => (
                        <span key={x.id} className="hd-part">
                          {i > 0 && (
                            <span className="faint" aria-hidden="true">
                              ·
                            </span>
                          )}
                          <FieldChange e={x} />
                        </span>
                      ))}
                    {e.field === "attachment" && <span className="hd-file">{e.new_text ?? e.old_text}</span>}
                    {e.field === "description" && e.old_body && e.new_body && <span className="muted">{lineSummary(e)}</span>}
                    {undone && <span className="chip chip-line chip-xs">undone</span>}
                    {lost && <span className="chip chip-warn chip-xs">Not kept</span>}
                    <span className={actorChip(e.actor)} title={e.actor}>
                      {actorLabel(e.actor)}
                    </span>
                    <time className="faint history-time hd-time" dateTime={new Date(e.at).toISOString()} title={new Date(e.at).toLocaleString()}>
                      {clock(e.at)}
                    </time>
                    {comparable && (
                      <button type="button" className="btn btn-sm" onClick={() => setCompare(e)}>
                        Compare
                      </button>
                    )}
                    {lost && (
                      <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void useVersion(c)}>
                        Use this version
                      </button>
                    )}
                    {canUndo && (
                      <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void undo(c)}>
                        {restore ? "Restore" : "Undo"}
                      </button>
                    )}
                  </div>
                  <CardBody c={c} />
                  {lost && (
                    <p className="hd-lost-note">
                      Another device changed this at about the same time, and sync kept its later edit.
                    </p>
                  )}
                </li>
              );
            })}
          </ol>
        </section>
      ))}
      {compare && <CompareDialog e={compare} onClose={() => setCompare(null)} />}
    </div>
  );
}

function CompareDialog({ e, onClose }: { e: TicketEvent; onClose: () => void }) {
  const rows = sideBySide(lines(e.old_body), lines(e.new_body));
  const title = e.field === "description" ? "Description changes" : "Comment changes";
  return (
    <Modal title={title} onClose={onClose} width={900}>
      <div className="modal-body">
        <div className="modal-title">{title}</div>
        <p className="faint" style={{ margin: 0, fontSize: 12 }}>
          {actorLabel(e.actor)} · {new Date(e.at).toLocaleString()}
        </p>
        <div className="diff" role="table" aria-label="Before and after">
          <div className="diff-row diff-head" role="row">
            <span role="columnheader">Before</span>
            <span role="columnheader">After</span>
          </div>
          {rows.length === 0 && <p className="note">Both versions are empty.</p>}
          {rows.map((r, i) => (
            <div key={i} className={`diff-row diff-${r.kind}`} role="row">
              <span role="cell" className={r.left !== null && r.kind !== "same" ? "diff-del" : undefined}>
                {r.left ?? ""}
              </span>
              <span role="cell" className={r.right !== null && r.kind !== "same" ? "diff-ins" : undefined}>
                {r.right ?? ""}
              </span>
            </div>
          ))}
        </div>
      </div>
      <div className="modal-foot" style={{ padding: "12px 22px" }}>
        <button type="button" className="btn btn-sm" data-autofocus onClick={onClose}>
          Close
        </button>
      </div>
    </Modal>
  );
}
