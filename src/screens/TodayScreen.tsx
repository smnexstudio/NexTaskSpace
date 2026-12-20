// Today (design GToday): up to N focus tasks, a capacity bar, what is due,
// and ranked suggestions, in one column. Unfinished focus items roll
// over to the next day (the backend does that on the first load of a day).
import { useEffect, useState, type DragEvent, type KeyboardEvent } from "react";
import { api } from "../api";
import type { TicketSummary } from "../bindings/TicketSummary";
import type { TodayView } from "../bindings/TodayView";
import { EmptyState } from "../components/EmptyState";
import { Icon } from "../components/Icon";
import { startDragScroll } from "../lib/dragScroll";
import { STATUS_LABEL, dueLabel, formatMinutes, statusChip } from "../lib/format";
import { moveTicket } from "../lib/moves";
import { useNav } from "../store/nav";
import { invalidateData, keys, queryClient, useToday } from "../store/queries";
import { toastError, useToasts } from "../store/toast";
import { keysOf, keysText, matches } from "../lib/shortcuts";

/** How to reorder focus from the keyboard, with your keys. */
function reorderHint(): string {
  const u = keysOf("focus.up");
  const d = keysOf("focus.down");
  return u && d ? ` ${keysText(u)} or ${keysText(d)} to reorder.` : "";
}

const DRAG_TYPE = "application/x-nts-ticket";
const FOCUS_COLS = "44px 84px minmax(0, 1fr) 140px 72px 110px 56px";
const LIST_COLS = "84px minmax(0, 1fr) 140px 130px 64px";

function longDate(iso: string): string {
  return new Date(`${iso}T00:00:00`).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" });
}

/** Refetches Today just after local midnight so the date and rollover stay current. */
function useMidnightRefresh() {
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const schedule = () => {
      const next = new Date();
      next.setHours(24, 0, 5, 0);
      timer = setTimeout(() => {
        void queryClient.invalidateQueries({ queryKey: keys.today });
        schedule();
      }, next.getTime() - Date.now());
    };
    schedule();
    return () => clearTimeout(timer);
  }, []);
}

async function addToFocus(id: string) {
  try {
    await api.planAdd(id);
    invalidateData();
  } catch (e) {
    toastError(e);
  }
}

/**
 * Takes a task out of focus and says where it went: back to Overdue and due
 * soon, or to Suggestions, with Undo.
 */
async function removeFromFocus(t: TicketSummary) {
  try {
    await api.planRemove(t.id);
    invalidateData();
    const v = await queryClient.fetchQuery({ queryKey: keys.today, queryFn: api.getToday, staleTime: 0 });
    const where = v.due.some((x) => x.id === t.id)
      ? "Overdue and due soon"
      : v.suggestions.some((x) => x.id === t.id)
        ? "Suggestions"
        : null;
    useToasts.getState().push("info", where ? `${t.key} moved back to ${where}` : `${t.key} removed from today's focus`, {
      actions: [{ label: "Undo", run: () => void addToFocus(t.id) }],
    });
  } catch (e) {
    toastError(e);
  }
}

async function reorder(ids: string[]) {
  try {
    await api.planReorder(ids);
    invalidateData();
  } catch (e) {
    toastError(e);
  }
}

export function TodayScreen() {
  const q = useToday();
  useMidnightRefresh();

  if (q.isError) {
    return (
      <div className="page">
        <EmptyState icon="today" title="Could not load Today">
          {q.error.message}
        </EmptyState>
      </div>
    );
  }
  const v = q.data;
  return (
    <div className="page">
      <div className="page-head">
        <div>
          <div className="muted" style={{ fontSize: 13 }}>
            {v ? longDate(v.date) : " "}
          </div>
          <h1 className="page-title">Today</h1>
        </div>
        <button
          type="button"
          className="btn btn-sm"
          onClick={() => document.getElementById("suggestions")?.scrollIntoView({ behavior: "smooth" })}
        >
          Plan the day
        </button>
      </div>
      {v && <TodayBody v={v} />}
    </div>
  );
}

function TodayBody({ v }: { v: TodayView }) {
  const over = v.planned_minutes > v.capacity_minutes;
  const pct = (a: number, b: number) => `${b > 0 ? Math.min(100, Math.round((a / b) * 100)) : 0}%`;
  // Planned time shows against the daily capacity as a bar: the one place
  // the over-capacity state is drawn, besides a chip on Today's focus.
  const stats: { label: string; value: string; of?: string; pct?: string; color?: string }[] = [
    {
      label: "Done today",
      value: String(v.done_today),
      of: v.focus.length > 0 ? `of ${v.focus.length} planned` : undefined,
    },
    {
      label: "Planned time",
      value: formatMinutes(v.planned_minutes) || "0m",
      of: v.capacity_minutes > 0 ? `/ ${formatMinutes(v.capacity_minutes)}` : undefined,
      pct: v.capacity_minutes > 0 ? pct(v.planned_minutes, v.capacity_minutes) : undefined,
      color: over ? "var(--warn)" : "var(--accent)",
    },
    {
      label: "In progress (WIP limit)",
      value: String(v.in_progress),
      of: `/ ${v.wip_limit}`,
      pct: pct(v.in_progress, v.wip_limit),
      color: v.in_progress > v.wip_limit ? "var(--bad)" : "var(--info)",
    },
    {
      label: "Active projects",
      value: String(v.active_projects),
      of: `/ ${v.active_project_cap}`,
      pct: pct(v.active_projects, v.active_project_cap),
      color: "var(--warn)",
    },
  ];

  return (
    <>
      <div className="stat-grid">
        {stats.map((s) => (
          <div key={s.label} className="card card-pad stat">
            <div className="stat-label">{s.label}</div>
            <div className="stat-value" style={s.pct ? undefined : { color: s.color }}>
              {s.value}
              {s.of && <span className="stat-of"> {s.of}</span>}
            </div>
            {s.pct && (
              <div
                className="bar"
                role="progressbar"
                aria-label={s.label}
                aria-valuenow={parseInt(s.pct, 10)}
                aria-valuemin={0}
                aria-valuemax={100}
              >
                <span style={{ width: s.pct, background: s.color }} />
              </div>
            )}
          </div>
        ))}
      </div>

      <div className="today-main">
          <FocusCard v={v} over={over} />
          {v.due.length > 0 && <DueCard v={v} />}
          <section id="suggestions" className="card" style={{ overflow: "hidden" }} aria-label="Suggestions">
            <div className="card-head">
              <h2 className="card-title" style={{ flex: 1 }}>
                Suggestions
              </h2>
              <span className="muted" style={{ fontSize: 13 }}>
                Due first, then priority. Drag one into focus.
              </span>
            </div>
            {v.suggestions.length === 0 ? (
              <EmptyState icon="board" title="Nothing to suggest">
                Open tasks from active projects show here.
              </EmptyState>
            ) : (
              <PlanList tickets={v.suggestions} full={v.focus.length >= v.focus_max} today={v.date} />
            )}
          </section>
      </div>
    </>
  );
}

/** How many overdue and due-soon tasks show before "Show all". */
const DUE_SHOWN = 5;

/**
 * Overdue and due soon: the counts in the header (each opens the list), the
 * oldest few rows, and Show all for the rest. Never added to focus for you.
 */
function DueCard({ v }: { v: TodayView }) {
  const go = useNav((s) => s.go);
  const [all, setAll] = useState(false);
  const shown = all ? v.due : v.due.slice(0, DUE_SHOWN);
  return (
    <section className="card" style={{ overflow: "hidden" }} aria-label="Overdue and due soon">
      <div className="card-head">
        <h2 className="card-title" style={{ flex: 1 }}>
          Overdue and due soon
        </h2>
        {v.overdue_count > 0 && (
          <button
            type="button"
            className="chip chip-bad chip-btn"
            onClick={() => go({ name: "list", due: "overdue" })}
            title="Show overdue tasks in active projects"
          >
            {v.overdue_count} overdue
          </button>
        )}
        {v.due_week_count > 0 && (
          <button
            type="button"
            className="chip chip-warn chip-btn"
            onClick={() => go({ name: "list", due: "week" })}
            title="Show tasks due from today to Sunday in active projects"
          >
            {v.due_week_count} due this week
          </button>
        )}
      </div>
      <PlanList tickets={shown} full={v.focus.length >= v.focus_max} today={v.date} />
      {v.due.length > DUE_SHOWN && (
        <div className="card-more">
          <button type="button" className="btn btn-sm btn-ghost" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? "Show fewer" : `Show all ${v.due.length}`}
          </button>
        </div>
      )}
    </section>
  );
}

function FocusCard({ v, over }: { v: TodayView; over: boolean }) {
  const go = useNav((s) => s.go);
  const [dropping, setDropping] = useState(false);
  const ids = v.focus.map((t) => t.id);

  function onDrop(e: DragEvent, beforeId?: string) {
    e.preventDefault();
    e.stopPropagation();
    setDropping(false);
    const id = e.dataTransfer.getData(DRAG_TYPE);
    if (!id) return;
    if (ids.includes(id)) {
      const rest = ids.filter((x) => x !== id);
      const at = beforeId ? rest.indexOf(beforeId) : rest.length;
      rest.splice(at === -1 ? rest.length : at, 0, id);
      if (rest.join() !== ids.join()) void reorder(rest);
    } else {
      void addToFocus(id);
    }
  }

  function onRowKey(e: KeyboardEvent, i: number) {
    const up = matches(e, "focus.up");
    if (!up && !matches(e, "focus.down")) return;
    const j = up ? i - 1 : i + 1;
    if (j < 0 || j >= ids.length) return;
    e.preventDefault();
    const next = [...ids];
    [next[i], next[j]] = [next[j], next[i]];
    void reorder(next);
  }

  return (
    <section
      className={dropping ? "card drop-target" : "card"}
      style={{ overflow: "hidden" }}
      aria-label="Today's focus"
      onDragOver={(e) => {
        if (!e.dataTransfer.types.includes(DRAG_TYPE)) return;
        e.preventDefault();
        setDropping(true);
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDropping(false);
      }}
      onDrop={(e) => onDrop(e)}
    >
      <div className="card-head">
        <h2 className="card-title" style={{ flex: 1 }}>
          Today's focus
        </h2>
        {over && (
          <span
            className="chip chip-warn"
            role="status"
            title={`Planned ${formatMinutes(v.planned_minutes)} is over your ${formatMinutes(v.capacity_minutes)} daily capacity. Drop a task or trim an estimate.`}
          >
            {formatMinutes(v.planned_minutes - v.capacity_minutes)} over capacity
          </span>
        )}
        <span className="muted" style={{ fontSize: 13, whiteSpace: "nowrap" }}>
          {v.focus.length} of {v.focus_max}
        </span>
        <button type="button" className="btn btn-sm btn-ghost" onClick={() => go({ name: "board" })}>
          <Icon name="plus" small />
          Add from board
        </button>
      </div>
      {v.focus.length === 0 ? (
        <EmptyState icon="today" title="Nothing planned yet">
          Pick up to {v.focus_max} tasks from the suggestions below, or drag one here.
        </EmptyState>
      ) : (
        <div className="gt gt-wide" role="table" aria-label="Focus tasks">
          <div className="gt-row gt-head" role="row" style={{ ["--cols" as string]: FOCUS_COLS }}>
            <span role="columnheader">
              <span className="sr-only">Done</span>
            </span>
            <span role="columnheader">Key</span>
            <span role="columnheader">Task</span>
            <span role="columnheader">Project</span>
            <span role="columnheader">Estimate</span>
            <span role="columnheader">Status</span>
            <span role="columnheader">
              <span className="sr-only">Remove</span>
            </span>
          </div>
          {v.focus.map((t, i) => (
            <div
              key={t.id}
              className={t.status === "done" ? "gt-row focus-row is-done" : "gt-row focus-row"}
              role="row"
              tabIndex={0}
              aria-label={`${t.key} ${t.title}.${reorderHint()}`}
              style={{ ["--cols" as string]: FOCUS_COLS }}
              draggable
              onDragStart={(e) => {
                e.dataTransfer.setData(DRAG_TYPE, t.id);
                e.dataTransfer.effectAllowed = "move";
                startDragScroll(e.currentTarget);
              }}
              onDragOver={(e) => {
                if (e.dataTransfer.types.includes(DRAG_TYPE)) e.preventDefault();
              }}
              onDrop={(e) => onDrop(e, t.id)}
              onKeyDown={(e) => onRowKey(e, i)}
            >
              <span role="cell">
                <input
                  type="checkbox"
                  className="check"
                  checked={t.status === "done"}
                  aria-label={`Mark done: ${t.title}`}
                  onChange={(e) => void moveTicket(t, e.target.checked ? "done" : "todo")}
                />
              </span>
              <span role="cell" className="key">
                {t.key}
              </span>
              <span role="cell" className="focus-title">
                <button type="button" className="gt-title link-btn" onClick={() => go({ name: "ticket", id: t.id })}>
                  {t.title}
                </button>
              </span>
              <span role="cell" className="cell-project">
                <span className="sqs" style={{ background: t.project_color }} />
                {t.project_name}
              </span>
              <span role="cell" className="mono muted" style={{ fontSize: 12 }}>
                {formatMinutes(t.estimate_minutes)}
              </span>
              <span role="cell">
                <span className={statusChip(t.status)}>{STATUS_LABEL[t.status]}</span>
              </span>
              <span role="cell" className="focus-x">
                <button
                  type="button"
                  className="btn btn-ghost btn-icon focus-remove"
                  aria-label={`Remove ${t.key} from today`}
                  onClick={() => void removeFromFocus(t)}
                >
                  <Icon name="close" small />
                </button>
              </span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

function PlanList({ tickets, full, today }: { tickets: TicketSummary[]; full: boolean; today: string }) {
  const go = useNav((s) => s.go);
  return (
    <div className="gt gt-wide" role="table">
      {tickets.map((t) => {
        const due = t.due_date ? dueLabel(t.due_date, today) : null;
        return (
          <div
            key={t.id}
            className="gt-row"
            role="row"
            style={{ ["--cols" as string]: LIST_COLS }}
            draggable
            onDragStart={(e) => {
              e.dataTransfer.setData(DRAG_TYPE, t.id);
              e.dataTransfer.effectAllowed = "copy";
              startDragScroll(e.currentTarget);
            }}
          >
            <span role="cell" className="key">
              {t.key}
            </span>
            <span role="cell">
              <button type="button" className="gt-title link-btn" onClick={() => go({ name: "ticket", id: t.id })}>
                {t.title}
              </button>
            </span>
            <span role="cell" className="cell-project">
              <span className="sqs" style={{ background: t.project_color }} />
              {t.project_name}
            </span>
            <span role="cell">
              {due ? (
                <span className={`${due.cls} chip-fit`} title={due.title}>{due.text}</span>
              ) : (
                <span className={statusChip(t.status)}>{STATUS_LABEL[t.status]}</span>
              )}
            </span>
            <span role="cell">
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                disabled={full}
                title={full ? "Today's focus is full" : "Add to today's focus"}
                aria-label={`Add ${t.key} to focus`}
                onClick={() => void addToFocus(t.id)}
              >
                Add
              </button>
            </span>
          </div>
        );
      })}
    </div>
  );
}
