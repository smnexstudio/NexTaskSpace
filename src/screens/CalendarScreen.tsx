// Calendar: open tasks on their due dates, releases, and how each day's
// Today plan went. Month or week; drag a task to another day to change its
// due date, or onto the No due date panel to clear it. Narrow windows get a
// compact month with the chosen day's tasks below it.
import { useMemo, useRef, useState, type DragEvent, type ReactNode } from "react";
import { api } from "../api";
import type { CalendarRelease } from "../bindings/CalendarRelease";
import type { CalendarView } from "../bindings/CalendarView";
import type { PlanDay } from "../bindings/PlanDay";
import type { TicketSummary } from "../bindings/TicketSummary";
import { EmptyState } from "../components/EmptyState";
import { Icon } from "../components/Icon";
import { ProjectHeader } from "../components/ProjectHeader";
import {
  addDays,
  addMonths,
  dateOfMs,
  dayLong,
  dayTitle,
  monthDays,
  monthStart,
  monthTitle,
  parseIso,
  weekDays,
  weekTitle,
  weekdayNames,
} from "../lib/dates";
import { formatMinutes, isoDate } from "../lib/format";
import { MEDIUM_QUERY, useMedia, useNarrow } from "../lib/layout";
import { useNav } from "../store/nav";
import { invalidateData, useCalendar, useProjects } from "../store/queries";
import { toastError, useToasts } from "../store/toast";

type View = "month" | "week";

const VIEW_KEY = "nts.calendarView";
const DONE_KEY = "nts.calendarShowDone";
const PANEL_KEY = "nts.calendarNoDate";
/** Drag data type for a task being moved to another day. */
const DRAG_TYPE = "application/x-nts-ticket";
/** Chips a month cell shows before "+N more". */
const PER_CELL = 3;
/** No due date rows shown before "Show more". */

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Remembered for this session only.
  }
}

type Day = {
  date: string;
  due: TicketSummary[];
  done: TicketSummary[];
  releases: CalendarRelease[];
  plan?: PlanDay;
};

/** What each day of the range holds. */
function byDay(v: CalendarView | undefined, dates: string[], showDone: boolean): Map<string, Day> {
  const out = new Map<string, Day>(dates.map((d) => [d, { date: d, due: [], done: [], releases: [] }]));
  if (!v) return out;
  for (const t of v.due) if (t.due_date) out.get(t.due_date)?.due.push(t);
  if (showDone) for (const t of v.done) if (t.done_at) out.get(dateOfMs(t.done_at))?.done.push(t);
  for (const r of v.releases) out.get(r.date)?.releases.push(r);
  for (const p of v.plan_days) {
    const d = out.get(p.date);
    if (d) d.plan = p;
  }
  return out;
}

/** Changes due dates, with Undo in the toast. */
async function setDue(changes: { t: TicketSummary; due: string | null }[]) {
  const real = changes.filter((c) => (c.t.due_date ?? null) !== c.due);
  if (real.length === 0) return;
  try {
    for (const c of real) await api.updateTicket(c.t.id, { due_date: c.due });
  } catch (e) {
    toastError(e);
  } finally {
    invalidateData();
  }
  const one = real[0];
  const text =
    real.length > 1
      ? `${real.length} tasks are due ${dayTitle(one.due ?? "")}`
      : one.due
        ? `${one.t.key} is due ${dayTitle(one.due)}`
        : `${one.t.key} has no due date`;
  const undo = async () => {
    try {
      for (const c of real) await api.updateTicket(c.t.id, { due_date: c.t.due_date ?? null });
    } catch (e) {
      toastError(e);
    } finally {
      invalidateData();
    }
  };
  useToasts.getState().push("info", text, {
    actions: [{ label: "Undo", run: () => void undo() }],
  });
}

function PriorityMark({ t }: { t: TicketSummary }) {
  if (t.priority !== "urgent" && t.priority !== "high") return null;
  const label = t.priority === "urgent" ? "Urgent" : "High priority";
  return (
    <svg className={`cal-prio cal-prio-${t.priority}`} viewBox="0 0 12 12" role="img" aria-label={label}>
      <title>{label}</title>
      <path d={t.priority === "urgent" ? "M2.5 6 6 2.5 9.5 6M2.5 9.5 6 6l3.5 3.5" : "M2.5 8 6 4.5 9.5 8"} />
    </svg>
  );
}

function ReleaseMark({ r }: { r: CalendarRelease }) {
  const label = r.shipped ? `${r.project_key} ${r.name} shipped` : `${r.project_key} ${r.name} due`;
  return (
    <span className={r.shipped ? "cal-release shipped" : "cal-release"} title={label}>
      <svg viewBox="0 0 10 10" aria-hidden="true">
        <path d="M5 .8 9.2 5 5 9.2.8 5z" />
      </svg>
      <span className="cal-release-name">{r.shipped ? `${r.name} shipped` : r.name}</span>
    </span>
  );
}

type DragProps = {
  readOnly: boolean;
  onDragStart: (t: TicketSummary) => void;
};

/** A task on a day: opens it; drag it to another day to change its due date. */
function Chip({
  t,
  today,
  done,
  drag,
  wide,
}: {
  t: TicketSummary;
  today: string;
  done?: boolean;
  drag: DragProps;
  wide?: boolean;
}) {
  const go = useNav((s) => s.go);
  const overdue = !done && !!t.due_date && t.due_date < today;
  const canDrag = !done && !drag.readOnly;
  const cls = [
    "cal-chip",
    wide ? "cal-card" : "",
    overdue ? "overdue" : "",
    done ? "done" : "",
    t.blocked ? "blocked" : "",
  ]
    .filter(Boolean)
    .join(" ");
  const state = done ? ", done" : overdue ? ", overdue" : t.blocked ? ", blocked" : "";
  return (
    <button
      type="button"
      className={cls}
      draggable={canDrag}
      onDragStart={(e) => {
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData(DRAG_TYPE, t.id);
        e.dataTransfer.setData("text/plain", t.key);
        drag.onDragStart(t);
      }}
      onClick={() => go({ name: "ticket", id: t.id })}
      title={`${t.key} ${t.title}`}
      aria-label={`${t.key} ${t.title}${state}`}
    >
      <span className="cal-bar" style={{ background: t.project_color }} aria-hidden="true" />
      {wide ? (
        <span className="cal-card-body">
          <span className="cal-card-title">{t.title}</span>
          <span className="cal-card-meta">
            <span className="mono faint">{t.key}</span>
            {t.estimate_minutes ? <span className="muted">{formatMinutes(t.estimate_minutes)}</span> : null}
            <PriorityMark t={t} />
          </span>
        </span>
      ) : (
        <>
          <PriorityMark t={t} />
          <span className="cal-chip-title">{t.title}</span>
        </>
      )}
    </button>
  );
}

/** A drop target for tasks dragged from a day or the No due date panel. */
function useDrop(onDrop: (id: string) => void) {
  const [over, setOver] = useState(false);
  const props = {
    onDragOver: (e: DragEvent) => {
      if (!e.dataTransfer.types.includes(DRAG_TYPE)) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      setOver(true);
    },
    onDragLeave: (e: DragEvent) => {
      if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setOver(false);
    },
    onDrop: (e: DragEvent) => {
      const id = e.dataTransfer.getData(DRAG_TYPE);
      setOver(false);
      if (!id) return;
      e.preventDefault();
      onDrop(id);
    },
  };
  return { over, props };
}

function planText(p: PlanDay | undefined): { text: string; title: string } | null {
  if (!p || p.planned === 0) return null;
  return {
    text: `${p.done}/${p.planned}`,
    title: `${p.done} of ${p.planned} planned tasks done that day`,
  };
}

function MonthCell({
  day,
  inMonth,
  today,
  drag,
  expanded,
  onExpand,
  onDropTicket,
}: {
  day: Day;
  inMonth: boolean;
  today: string;
  drag: DragProps;
  expanded: boolean;
  onExpand: () => void;
  onDropTicket: (id: string, date: string) => void;
}) {
  const { over, props } = useDrop((id) => onDropTicket(id, day.date));
  const items = [...day.due.map((t) => ({ t, done: false })), ...day.done.map((t) => ({ t, done: true }))];
  const shown = expanded ? items : items.slice(0, PER_CELL);
  const plan = day.date <= today ? planText(day.plan) : null;
  const d = parseIso(day.date);
  const num =
    d.getDate() === 1 ? d.toLocaleDateString(undefined, { day: "numeric", month: "short" }) : String(d.getDate());
  const cls = ["cal-cell", inMonth ? "" : "out", day.date === today ? "today" : "", over ? "drop" : ""]
    .filter(Boolean)
    .join(" ");
  return (
    <div className={cls} role="gridcell" aria-label={dayLong(day.date)} {...(drag.readOnly ? {} : props)}>
      <div className="cal-cell-head">
        <span className="cal-num" aria-current={day.date === today ? "date" : undefined}>
          {num}
        </span>
        {day.releases.map((r) => (
          <ReleaseMark key={r.id} r={r} />
        ))}
        {plan && (
          <span className="cal-plan" title={plan.title}>
            <span className="sr-only">{plan.title}</span>
            <span aria-hidden="true">{plan.text}</span>
          </span>
        )}
      </div>
      {shown.map(({ t, done }) => (
        <Chip key={`${t.id}${done ? ":d" : ""}`} t={t} today={today} done={done} drag={drag} />
      ))}
      {items.length > PER_CELL && (
        <button type="button" className="link-btn cal-more" onClick={onExpand} aria-expanded={expanded}>
          {expanded ? "Show less" : `+${items.length - PER_CELL} more`}
        </button>
      )}
    </div>
  );
}

function WeekColumn({
  day,
  today,
  capacity,
  drag,
  onDropTicket,
}: {
  day: Day;
  today: string;
  capacity: number;
  drag: DragProps;
  onDropTicket: (id: string, date: string) => void;
}) {
  const { over, props } = useDrop((id) => onDropTicket(id, day.date));
  const load = day.due.reduce((s, t) => s + (t.estimate_minutes ?? 0), 0);
  const overCap = capacity > 0 && load > capacity;
  const pct = capacity > 0 ? Math.min(100, Math.round((load / capacity) * 100)) : 0;
  const plan = day.date <= today ? planText(day.plan) : null;
  const d = parseIso(day.date);
  const loadText = load ? `${formatMinutes(load)} of ${formatMinutes(capacity)}${overCap ? ", over" : ""}` : "Free";
  const cls = [
    "cal-col",
    day.date === today ? "today" : "",
    overCap ? "over" : "",
    over ? "drop" : "",
    d.getDay() % 6 === 0 ? "weekend" : "",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <section className={cls} aria-label={dayLong(day.date)} {...(drag.readOnly ? {} : props)}>
      <div className="cal-col-head">
        <span className="muted">{d.toLocaleDateString(undefined, { weekday: "short" })}</span>
        <span className="cal-col-num" aria-current={day.date === today ? "date" : undefined}>
          {d.getDate()}
        </span>
        {plan && (
          <span className="cal-plan" title={plan.title}>
            <span className="sr-only">{plan.title}</span>
            <span aria-hidden="true">{plan.text}</span>
          </span>
        )}
      </div>
      {day.releases.map((r) => (
        <ReleaseMark key={r.id} r={r} />
      ))}
      <div className="cal-load">
        <div className="bar" role="img" aria-label={`Due: ${loadText}`}>
          <span
            style={{
              width: `${pct}%`,
              background: overCap ? "var(--warn)" : undefined,
            }}
          />
        </div>
        <span className={overCap ? "cal-load-text over" : "cal-load-text"}>{loadText}</span>
      </div>
      {day.due.map((t) => (
        <Chip key={t.id} t={t} today={today} drag={drag} wide />
      ))}
      {day.done.map((t) => (
        <Chip key={`${t.id}:d`} t={t} today={today} done drag={drag} wide />
      ))}
      {day.due.length + day.done.length === 0 && <p className="cal-empty">Nothing due</p>}
    </section>
  );
}

/** Open tasks with no due date; drop a task here to clear its date. */
function NoDatePanel({
  v,
  open,
  onToggle,
  drag,
  onDropTicket,
}: {
  v: CalendarView | undefined;
  open: boolean;
  onToggle: () => void;
  drag: DragProps;
  onDropTicket: (id: string) => void;
}) {
  const go = useNav((s) => s.go);
  const { over, props } = useDrop(onDropTicket);
  const count = v?.no_date_count ?? 0;
  if (!open) {
    return (
      <aside className="cal-rail" aria-label="No due date">
        <button
          type="button"
          className="cal-rail-btn"
          aria-expanded={false}
          aria-controls="cal-nodate"
          onClick={onToggle}
        >
          <Icon name="chevronRight" small />
          <span className="cal-rail-label">No due date</span>
          <span className="chip chip-accent">{count}</span>
          <span className="sr-only">Show the No due date panel</span>
        </button>
      </aside>
    );
  }
  const list = v?.no_date ?? [];
  return (
    <aside
      id="cal-nodate"
      className={over ? "cal-panel drop" : "cal-panel"}
      aria-labelledby="cal-nodate-title"
      {...(drag.readOnly ? {} : props)}
    >
      <div className="cal-panel-head">
        <h2 id="cal-nodate-title" className="cal-panel-title">
          No due date
        </h2>
        <button
          type="button"
          className="icon-btn"
          aria-expanded
          aria-controls="cal-nodate"
          aria-label="Hide the No due date panel"
          onClick={onToggle}
        >
          <Icon name="chevronRight" small />
        </button>
      </div>
      <p className="muted cal-panel-sub">
        {count === 0
          ? "Every open task has a due date."
          : `${count} open ${count === 1 ? "task" : "tasks"}. ${drag.readOnly ? "" : "Drag one onto a day."}`}
      </p>
      <div className="cal-panel-scroll">
        <div className="cal-panel-list">
          {list.map((t) => (
            <button
              key={t.id}
              type="button"
              className="cal-nodate"
              draggable={!drag.readOnly}
              onDragStart={(e) => {
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData(DRAG_TYPE, t.id);
                e.dataTransfer.setData("text/plain", t.key);
                drag.onDragStart(t);
              }}
              onClick={() => go({ name: "ticket", id: t.id })}
              aria-label={`${t.key} ${t.title}`}
            >
              {!drag.readOnly && <Icon name="grip" small />}
              <span className="cal-bar tall" style={{ background: t.project_color }} aria-hidden="true" />
              <span className="cal-nodate-body">
                <span className="cal-nodate-title">{t.title}</span>
                <span className="mono faint cal-nodate-meta">
                  {t.key}
                  {t.estimate_minutes ? ` · ${formatMinutes(t.estimate_minutes)}` : ""}
                </span>
              </span>
            </button>
          ))}
        </div>
      </div>
    </aside>
  );
}

/** A date field behind a button, for narrow windows where dragging is awkward. */
function DateEdit({ t, label, readOnly }: { t: TicketSummary; label: string; readOnly: boolean }) {
  const [open, setOpen] = useState(false);
  if (readOnly) return null;
  if (!open) {
    return (
      <button type="button" className="btn btn-sm" onClick={() => setOpen(true)} aria-label={`${label}: ${t.key}`}>
        {label}
      </button>
    );
  }
  return (
    <input
      type="date"
      className="input input-sm cal-date-input"
      aria-label={`Due date for ${t.key}`}
      defaultValue={t.due_date ?? ""}
      autoFocus
      onKeyDown={(e) => e.key === "Escape" && setOpen(false)}
      onBlur={() => setOpen(false)}
      onChange={(e) => {
        setOpen(false);
        void setDue([{ t, due: e.target.value || null }]);
      }}
    />
  );
}

function AgendaRow({
  t,
  today,
  done,
  readOnly,
}: {
  t: TicketSummary;
  today: string;
  done?: boolean;
  readOnly: boolean;
}) {
  const go = useNav((s) => s.go);
  const overdue = !done && !!t.due_date && t.due_date < today;
  return (
    <div className={overdue ? "cal-agenda-row overdue" : done ? "cal-agenda-row done" : "cal-agenda-row"}>
      <span className="cal-bar tall" style={{ background: t.project_color }} aria-hidden="true" />
      <button type="button" className="cal-agenda-open" onClick={() => go({ name: "ticket", id: t.id })}>
        <span className="cal-agenda-title">{t.title}</span>
        <span className="cal-card-meta">
          <span className="mono faint">{t.key}</span>
          {t.estimate_minutes ? <span className="muted">{formatMinutes(t.estimate_minutes)}</span> : null}
          <PriorityMark t={t} />
          {done && <span className="muted">Done</span>}
        </span>
      </button>
      {!done && <DateEdit t={t} label="Change date" readOnly={readOnly} />}
    </div>
  );
}

/** Narrow windows: a compact month (dots for tasks) or a list of the week's days. */
function NarrowCalendar({
  view,
  days,
  map,
  v,
  today,
  anchor,
  readOnly,
}: {
  view: View;
  days: string[];
  map: Map<string, Day>;
  v: CalendarView | undefined;
  today: string;
  anchor: string;
  readOnly: boolean;
}) {
  const [selected, setSelected] = useState(today);
  const [noDateOpen, setNoDateOpen] = useState(false);
  const month = parseIso(monthStart(anchor)).getMonth();
  const sel = map.get(selected);
  const names = weekdayNames("narrow");
  return (
    <>
      {view === "month" ? (
        <>
          <div className="cal-mini" role="group" aria-label={monthTitle(anchor)}>
            {names.map((n, i) => (
              <span key={i} className="cal-mini-dow" aria-hidden="true">
                {n}
              </span>
            ))}
            {days.map((d) => {
              const day = map.get(d);
              const inMonth = parseIso(d).getMonth() === month;
              const n = (day?.due.length ?? 0) + (day?.done.length ?? 0);
              const dots = [...(day?.due ?? []), ...(day?.done ?? [])].slice(0, 3);
              return (
                <button
                  key={d}
                  type="button"
                  className={[
                    "cal-mini-day",
                    inMonth ? "" : "out",
                    d === today ? "today" : "",
                    d === selected ? "on" : "",
                  ]
                    .filter(Boolean)
                    .join(" ")}
                  aria-pressed={d === selected}
                  aria-label={`${dayLong(d)}${n ? `, ${n} ${n === 1 ? "task" : "tasks"}` : ""}${day?.releases.length ? ", release" : ""}`}
                  onClick={() => setSelected(d)}
                >
                  <span className="cal-mini-num">{parseIso(d).getDate()}</span>
                  <span className="cal-dots" aria-hidden="true">
                    {dots.map((t) => (
                      <span
                        key={t.id}
                        style={{
                          background:
                            t.due_date && t.due_date < today && t.status !== "done" ? "var(--bad)" : t.project_color,
                        }}
                      />
                    ))}
                    {day?.releases.length ? <span className="cal-dot-release" /> : null}
                  </span>
                </button>
              );
            })}
          </div>
          <section className="cal-agenda" aria-labelledby="cal-day-title">
            <h2 id="cal-day-title" className="cal-agenda-head">
              {selected === today ? `Today, ${dayTitle(selected)}` : dayTitle(selected)}
            </h2>
            {sel?.releases.map((r) => (
              <ReleaseMark key={r.id} r={r} />
            ))}
            {sel && sel.due.length + sel.done.length > 0 ? (
              <>
                {sel.due.map((t) => (
                  <AgendaRow key={t.id} t={t} today={today} readOnly={readOnly} />
                ))}
                {sel.done.map((t) => (
                  <AgendaRow key={`${t.id}:d`} t={t} today={today} done readOnly={readOnly} />
                ))}
              </>
            ) : (
              <p className="cal-empty">Nothing due on this day.</p>
            )}
          </section>
        </>
      ) : (
        days.map((d) => {
          const day = map.get(d);
          if (!day) return null;
          const load = day.due.reduce((s, t) => s + (t.estimate_minutes ?? 0), 0);
          const cap = v?.capacity_minutes ?? 0;
          const over = cap > 0 && load > cap;
          return (
            <section key={d} className={over ? "cal-agenda over" : "cal-agenda"} aria-label={dayLong(d)}>
              <div className="cal-agenda-head">
                <h2 className="cal-agenda-day">{d === today ? `Today, ${dayTitle(d)}` : dayTitle(d)}</h2>
                <span className={over ? "cal-load-text over" : "cal-load-text"}>
                  {load ? `${formatMinutes(load)} of ${formatMinutes(cap)}${over ? ", over" : ""}` : "Free"}
                </span>
              </div>
              {day.releases.map((r) => (
                <ReleaseMark key={r.id} r={r} />
              ))}
              {day.due.map((t) => (
                <AgendaRow key={t.id} t={t} today={today} readOnly={readOnly} />
              ))}
              {day.done.map((t) => (
                <AgendaRow key={`${t.id}:d`} t={t} today={today} done readOnly={readOnly} />
              ))}
            </section>
          );
        })
      )}
      <section className="cal-agenda cal-nodate-section" aria-labelledby="cal-nd-narrow">
        <h2 id="cal-nd-narrow" className="cal-agenda-head">
          <button
            type="button"
            className="cal-section-toggle"
            aria-expanded={noDateOpen}
            aria-controls="cal-nd-list"
            onClick={() => setNoDateOpen((o) => !o)}
          >
            <span className={noDateOpen ? "cal-chev open" : "cal-chev"}>
              <Icon name="chevronRight" small />
            </span>
            No due date
            <span className="chip chip-accent">{v?.no_date_count ?? 0}</span>
          </button>
        </h2>
        {noDateOpen && (
          <div id="cal-nd-list" className="cal-agenda-list">
            {(v?.no_date ?? []).map((t) => (
              <div key={t.id} className="cal-agenda-row">
                <span className="cal-bar tall" style={{ background: t.project_color }} aria-hidden="true" />
                <span className="cal-agenda-open static">
                  <span className="cal-agenda-title">{t.title}</span>
                  <span className="mono faint cal-nodate-meta">{t.key}</span>
                </span>
                <DateEdit t={t} label="Set date" readOnly={readOnly} />
              </div>
            ))}
          </div>
        )}
      </section>
    </>
  );
}

function Toolbar({ children }: { children: ReactNode }) {
  return (
    <div className="cal-toolbar" role="toolbar" aria-label="Calendar">
      {children}
    </div>
  );
}

export function CalendarScreen({ projectId }: { projectId?: string }) {
  const today = isoDate();
  const narrow = useNarrow();
  const medium = useMedia(MEDIUM_QUERY);
  const go = useNav((s) => s.go);
  const projects = useProjects();
  const [view, setViewState] = useState<View>(() => (stored(VIEW_KEY) === "week" ? "week" : "month"));
  const [anchor, setAnchor] = useState(today);
  const [filterProject, setFilterProject] = useState("");
  const [showDone, setShowDoneState] = useState(() => stored(DONE_KEY) === "1");
  const [panel, setPanel] = useState(() => stored(PANEL_KEY));
  const [expanded, setExpanded] = useState<string | null>(null);
  const dragging = useRef<TicketSummary | null>(null);

  const days = useMemo(() => (view === "month" ? monthDays(anchor) : weekDays(anchor)), [view, anchor]);
  const pid = projectId ?? (filterProject || null);
  const cal = useCalendar(days[0], days[days.length - 1], pid);
  const v = cal.data;
  const map = useMemo(() => byDay(v, days, showDone), [v, days, showDone]);
  const p = projectId ? projects.data?.find((x) => x.project.id === projectId) : undefined;
  const readOnly = p?.project.status === "archived";
  const panelOpen = panel ? panel === "open" : !medium;
  const month = parseIso(monthStart(anchor)).getMonth();

  const setView = (next: View) => {
    store(VIEW_KEY, next);
    setViewState(next);
  };
  const setShowDone = (on: boolean) => {
    store(DONE_KEY, on ? "1" : "0");
    setShowDoneState(on);
  };
  const togglePanel = () => {
    const next = panelOpen ? "closed" : "open";
    store(PANEL_KEY, next);
    setPanel(next);
  };
  const step = (dir: number) => setAnchor((a) => (view === "month" ? addMonths(a, dir) : addDays(a, 7 * dir)));

  /** The task being dropped: the one dragged here, or found in the data. */
  const find = (id: string): TicketSummary | undefined =>
    (dragging.current?.id === id ? dragging.current : undefined) ??
    [...(v?.due ?? []), ...(v?.overdue ?? []), ...(v?.no_date ?? [])].find((t) => t.id === id);
  const drag: DragProps = {
    readOnly,
    onDragStart: (t) => (dragging.current = t),
  };
  const dropOnDay = (id: string, date: string) => {
    const t = find(id);
    if (t) void setDue([{ t, due: date }]);
  };
  const dropOnPanel = (id: string) => {
    const t = find(id);
    if (t) void setDue([{ t, due: null }]);
  };

  if (projectId && projects.isSuccess && !p) {
    return (
      <div className="page">
        <EmptyState icon="board" title="Project not found">
          It may have been deleted.{" "}
          <button type="button" className="link-btn" onClick={() => go({ name: "today" })}>
            Go to Today
          </button>
        </EmptyState>
      </div>
    );
  }

  const overdue = v?.overdue ?? [];
  const active = (projects.data ?? []).filter((x) => x.project.status === "active");
  const title = view === "month" ? monthTitle(anchor) : weekTitle(anchor);
  const unit = view === "month" ? "month" : "week";

  return (
    <div className={narrow ? "page cal-page narrow" : "page cal-page"}>
      {p ? (
        <ProjectHeader p={p} view="calendar" />
      ) : (
        <div className="page-head">
          <h1 className="page-title">Calendar</h1>
        </div>
      )}
      <Toolbar>
        <div className="cal-nav">
          <button type="button" className="icon-btn cal-step" aria-label={`Previous ${unit}`} onClick={() => step(-1)}>
            <Icon name="chevronRight" small />
          </button>
          <button type="button" className="icon-btn" aria-label={`Next ${unit}`} onClick={() => step(1)}>
            <Icon name="chevronRight" small />
          </button>
          <h2 className="cal-title" aria-live="polite">
            {title}
          </h2>
          <button type="button" className="btn btn-sm" onClick={() => setAnchor(today)}>
            Today
          </button>
        </div>
        <div className="cal-tools">
          <div className="seg" role="group" aria-label="View">
            {(["month", "week"] as View[]).map((x) => (
              <button
                key={x}
                type="button"
                className={view === x ? "on" : ""}
                aria-pressed={view === x}
                onClick={() => setView(x)}
              >
                {x === "month" ? "Month" : "Week"}
              </button>
            ))}
          </div>
          {!projectId && (
            <label className="cal-filter">
              <span className={narrow ? "sr-only" : "muted"}>Project</span>
              <select
                className="input input-sm"
                value={filterProject}
                onChange={(e) => setFilterProject(e.target.value)}
              >
                <option value="">All active projects</option>
                {active.map((x) => (
                  <option key={x.project.id} value={x.project.id}>
                    {x.project.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          <label className="cal-check">
            <input type="checkbox" checked={showDone} onChange={(e) => setShowDone(e.target.checked)} />
            Show done
          </label>
        </div>
      </Toolbar>

      {overdue.length > 0 && (
        <div className="cal-overdue" role="status">
          <strong>{overdue.length} overdue</strong>
          <span className="cal-overdue-list">
            {overdue.slice(0, narrow ? 2 : 4).map((t) => (
              <button key={t.id} type="button" className="link-btn" onClick={() => go({ name: "ticket", id: t.id })}>
                {narrow ? t.title : `${t.key} ${t.title}`}
              </button>
            ))}
            {overdue.length > (narrow ? 2 : 4) && <span>and {overdue.length - (narrow ? 2 : 4)} more</span>}
          </span>
          {!readOnly && (
            <button
              type="button"
              className="btn btn-sm cal-overdue-btn"
              onClick={() => void setDue(overdue.map((t) => ({ t, due: today })))}
            >
              {overdue.length === 1 ? "Move to today" : `Move ${overdue.length === 2 ? "both" : "all"} to today`}
            </button>
          )}
        </div>
      )}

      {narrow ? (
        <NarrowCalendar view={view} days={days} map={map} v={v} today={today} anchor={anchor} readOnly={readOnly} />
      ) : (
        <div className={view === "week" ? "cal-body week" : "cal-body"}>
          <div className="cal-main">
            {view === "month" ? (
              <div className="cal-grid" role="grid" aria-label={title}>
                <div className="cal-row" role="row">
                  {weekdayNames().map((n) => (
                    <div key={n} className="cal-dow" role="columnheader">
                      {n}
                    </div>
                  ))}
                </div>
                {Array.from({ length: days.length / 7 }, (_, w) => (
                  <div key={w} className="cal-row" role="row">
                    {days.slice(w * 7, w * 7 + 7).map((d) => (
                      <MonthCell
                        key={d}
                        day={
                          map.get(d) ?? {
                            date: d,
                            due: [],
                            done: [],
                            releases: [],
                          }
                        }
                        inMonth={parseIso(d).getMonth() === month}
                        today={today}
                        drag={drag}
                        expanded={expanded === d}
                        onExpand={() => setExpanded((x) => (x === d ? null : d))}
                        onDropTicket={dropOnDay}
                      />
                    ))}
                  </div>
                ))}
              </div>
            ) : (
              <>
                {v && (
                  <WeekSummary
                    days={days.map((d) => map.get(d)).filter((d): d is Day => !!d)}
                    capacity={v.capacity_minutes}
                  />
                )}
                <div className="cal-week">
                  {days.map((d) => (
                    <WeekColumn
                      key={d}
                      day={
                        map.get(d) ?? {
                          date: d,
                          due: [],
                          done: [],
                          releases: [],
                        }
                      }
                      today={today}
                      capacity={v?.capacity_minutes ?? 0}
                      drag={drag}
                      onDropTicket={dropOnDay}
                    />
                  ))}
                </div>
              </>
            )}
            <p className="faint cal-legend">
              <span className="cal-release">
                <svg viewBox="0 0 10 10" aria-hidden="true">
                  <path d="M5 .8 9.2 5 5 9.2.8 5z" />
                </svg>
                Release due
              </span>
              <span className="cal-release shipped">
                <svg viewBox="0 0 10 10" aria-hidden="true">
                  <path d="M5 .8 9.2 5 5 9.2.8 5z" />
                </svg>
                Release shipped
              </span>
              <span>3/4: planned tasks done that day</span>
              {!readOnly && <span>Drag a task to another day to change its due date</span>}
            </p>
          </div>
          <NoDatePanel v={v} open={panelOpen} onToggle={togglePanel} drag={drag} onDropTicket={dropOnPanel} />
        </div>
      )}
    </div>
  );
}

function WeekSummary({ days, capacity }: { days: Day[]; capacity: number }) {
  const total = days.reduce((s, d) => s + d.due.reduce((a, t) => a + (t.estimate_minutes ?? 0), 0), 0);
  const over = days
    .map((d) => ({
      d,
      load: d.due.reduce((a, t) => a + (t.estimate_minutes ?? 0), 0),
    }))
    .filter((x) => capacity > 0 && x.load > capacity);
  return (
    <p className="cal-summary muted">
      <span>
        <strong className="cal-strong">{formatMinutes(total) || "0m"}</strong> due this week, against{" "}
        {formatMinutes(capacity * 7)} of capacity ({formatMinutes(capacity)} a day)
      </span>
      {over.length > 0 && (
        <span className="cal-summary-warn">
          {over.length === 1
            ? `${parseIso(over[0].d.date).toLocaleDateString(undefined, { weekday: "long" })} is over capacity by ${formatMinutes(over[0].load - capacity)}`
            : `${over.length} days are over capacity`}
        </span>
      )}
    </p>
  );
}
