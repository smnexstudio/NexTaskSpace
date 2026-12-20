// Kanban board (design GBoard): all projects, or one project. Cards move by
// drag and drop or, from the keyboard, with Alt+Left / Alt+Right (changeable).
// A project board can have columns of its own inside a stage (Ready, In
// progress, Review); the all-projects board shows the stages only.
import { Fragment, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import type { BoardSetup } from "../bindings/BoardSetup";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketSummary } from "../bindings/TicketSummary";
import { EmptyState } from "../components/EmptyState";
import { LabelChips } from "../components/LabelChip";
import { UpdatedBadge } from "../components/UpdatedBadge";
import { FilterBar, NO_FILTERS, toTicketFilter, type Filters } from "../components/FilterBar";
import { Icon } from "../components/Icon";
import { ProjectHeader } from "../components/ProjectHeader";
import {
  BOARD_STATUSES,
  STATUS_COLOR,
  STATUS_LABEL,
  TYPE_LABEL,
  dueLabel,
  isClosed,
  formatMinutes,
  startOfWeek,
  typeChip,
} from "../lib/format";
import { startDragScroll } from "../lib/dragScroll";
import { moveTicket } from "../lib/moves";
import { useNav } from "../store/nav";
import { invalidateData, useBoardColumns, useCounts, useEpics, useProjects, useSettings, useTickets } from "../store/queries";
import { api } from "../api";
import { LANE_MODES, buildLanes, lanePatchOf, loadLaneMode, saveLaneMode, type Lane, type LaneMode } from "../lib/lanes";
import { toastError, useToasts } from "../store/toast";
import { useUi } from "../store/ui";
import { keysOf, keysText, matches } from "../lib/shortcuts";
import { useNarrow } from "../lib/layout";

const STEP = 1024;

/** One column on the board: a stage's own column, or a custom one inside a stage. */
export interface BoardCol {
  /** Stable key: the stage for its own column, the column id for a custom one. */
  key: string;
  stage: TicketStatus;
  /** "" for the stage's own column. */
  columnId: string;
  title: string;
}

/** The stage's own name on a board: renamed, or the default. */
export function stageTitle(stage: TicketStatus, setup?: BoardSetup): string {
  return setup?.stage_names[stage] ?? (stage === "done" ? "Done this week" : STATUS_LABEL[stage]);
}

/** Board columns, left to right: each stage's own column, then its custom columns. */
export function boardColumns(setup?: BoardSetup): BoardCol[] {
  const out: BoardCol[] = [];
  for (const stage of BOARD_STATUSES) {
    out.push({ key: stage, stage, columnId: "", title: stageTitle(stage, setup) });
    for (const c of setup?.columns ?? []) {
      if (c.stage === stage) out.push({ key: c.id, stage, columnId: c.id, title: c.name });
    }
  }
  return out;
}

/** Which column a card sits in: its custom column if the board has it, else its stage's own. */
export function columnKeyOf(t: Pick<TicketSummary, "status" | "board_column_id">, cols: BoardCol[]): string {
  const custom = t.board_column_id ? cols.find((c) => c.columnId === t.board_column_id && c.stage === t.status) : undefined;
  return custom?.key ?? t.status;
}

/** Board position for a card dropped at `index` in `column` (which excludes the dragged card). */
export function positionAt(column: TicketSummary[], index: number): number {
  const prev = column[index - 1]?.position;
  const next = column[index]?.position;
  if (prev !== undefined && next !== undefined) return (prev + next) / 2;
  if (prev !== undefined) return prev + STEP;
  if (next !== undefined) return next - STEP;
  return STEP;
}

export function BoardScreen({ projectId }: { projectId?: string }) {
  const projects = useProjects();
  const settings = useSettings().data;
  const counts = useCounts().data;
  const setup = useBoardColumns(projectId).data;
  const go = useNav((s) => s.go);
  const [filters, setFilters] = useState<Filters>(NO_FILTERS);
  const p = projectId ? projects.data?.find((x) => x.project.id === projectId) : undefined;
  const weekStart = useMemo(() => startOfWeek(), []);
  // Narrow windows show one column, picked from the pills.
  const narrow = useNarrow();
  const [picked, setPicked] = useState<string>("todo");

  const base = toTicketFilter(projectId ? { ...filters, projectId } : filters);
  const tickets = useTickets({
    ...base,
    statuses: BOARD_STATUSES,
    active_projects_only: !projectId,
    done_since: weekStart,
  });

  const cols = useMemo(() => boardColumns(projectId ? setup : undefined), [projectId, setup]);
  const cards = useMemo(() => {
    const by = new Map<string, TicketSummary[]>(cols.map((c) => [c.key, []]));
    for (const t of tickets.data ?? []) by.get(columnKeyOf(t, cols))?.push(t);
    for (const list of by.values()) list.sort((a, b) => a.position - b.position);
    return by;
  }, [tickets.data, cols]);

  // Swimlanes: project boards only, and not in the one-column narrow view.
  const epics = useEpics(projectId).data;
  const [modes, setModes] = useState<Record<string, LaneMode>>({});
  const laneMode: LaneMode = projectId ? (modes[projectId] ?? loadLaneMode(projectId)) : "none";
  const setLaneMode = (m: LaneMode) => {
    if (!projectId) return;
    saveLaneMode(projectId, m);
    setModes((x) => ({ ...x, [projectId]: m }));
  };
  const [folded, setFolded] = useState<Set<string>>(new Set());
  const lanes = useMemo(() => buildLanes(laneMode, epics ?? [], tickets.data ?? []), [laneMode, epics, tickets.data]);
  const lanesOn = !!projectId && !narrow && laneMode !== "none";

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

  const wip = counts?.in_progress ?? 0;
  const limit = settings?.wip_limit ?? 3;
  const activeCount = (projects.data ?? []).filter((x) => x.project.status === "active").length;
  const readOnly = p?.project.status === "archived";
  const countLabel = (c: BoardCol) =>
    c.key === "in_progress" ? `${wip} / ${limit}` : String(cards.get(c.key)?.length ?? 0);
  const pickedCol = cols.find((c) => c.key === picked) ?? cols[0];
  const common = { cols, showProject: !projectId, projectId, readOnly, keepColumn: !projectId };

  return (
    <div className="page">
      {p ? (
        <ProjectHeader p={p} view="board" />
      ) : (
        <div className="page-head">
          <div style={{ display: "flex", gap: 10, alignItems: "center", flexWrap: "wrap" }}>
            <h1 className="page-title">All projects</h1>
            <span className="chip">Kanban</span>
            <WipChip wip={wip} limit={limit} />
          </div>
          <div className="seg" role="group" aria-label="View">
            <button type="button" className="on" aria-pressed="true">
              Board
            </button>
            <button type="button" aria-pressed="false" onClick={() => go({ name: "list" })}>
              List
            </button>
          </div>
        </div>
      )}
      {/* A project board shows the WIP count on its In progress column. */}
      <div className="board-tools">
        <FilterBar value={filters} onChange={setFilters} showProject={!projectId} epicsOf={projectId} />
        {projectId && !narrow && (
          <div className="board-lanes-pick">
            <span className="muted" id="lanes-label">
              Lanes
            </span>
            <div className="seg" role="group" aria-labelledby="lanes-label">
              {LANE_MODES.map((m) => (
                <button
                  key={m.mode}
                  type="button"
                  className={laneMode === m.mode ? "on" : undefined}
                  aria-pressed={laneMode === m.mode}
                  onClick={() => setLaneMode(m.mode)}
                >
                  {m.label}
                </button>
              ))}
            </div>
          </div>
        )}
      </div>
      {!projectId && projects.isSuccess && activeCount === 0 ? (
        <section className="card">
          <EmptyState icon="board" title="No active projects">
            The board shows tasks from active projects.{" "}
            <button type="button" className="link-btn" onClick={() => useUi.getState().openProjectDialog("new")}>
              Create a project
            </button>{" "}
            or resume a paused one.
          </EmptyState>
        </section>
      ) : narrow ? (
        <div className="board-one">
          <ColumnPills
            cols={cols}
            cards={cards}
            picked={pickedCol.key}
            onPick={setPicked}
            countLabel={countLabel}
            readOnly={readOnly}
            keepColumn={!projectId}
          />
          <Column
            key={pickedCol.key}
            col={pickedCol}
            cards={cards.get(pickedCol.key) ?? []}
            countLabel={countLabel(pickedCol)}
            onMoved={setPicked}
            {...common}
          />
        </div>
      ) : lanesOn ? (
        <div className="board-scroll board-scroll-lanes">
          <div className="board-lanes" style={{ "--cols": cols.length } as CSSProperties}>
            {cols.map((c) => (
              <div key={c.key} className="kcol-top">
                <ColumnHead col={c} countLabel={countLabel(c)} readOnly={readOnly} projectId={projectId} />
              </div>
            ))}
            {lanes.map((l) => {
              const fold = `${projectId}:${laneMode}:${l.key}`;
              const open = !folded.has(fold);
              const per = cols.map((c) => (cards.get(c.key) ?? []).filter(l.match));
              const n = per.reduce((s, x) => s + x.length, 0);
              const summary = `${n} ${n === 1 ? "task" : "tasks"}${open ? "" : ` · ${per.map((x) => x.length).join(" / ")}`}`;
              return (
                <Fragment key={l.key}>
                  <div className="lane-head">
                    <button
                      type="button"
                      className="lane-toggle"
                      aria-expanded={open}
                      onClick={() =>
                        setFolded((s) => {
                          const next = new Set(s);
                          if (open) next.add(fold);
                          else next.delete(fold);
                          return next;
                        })
                      }
                    >
                      <Icon name={open ? "chevronDown" : "chevronRight"} small />
                      <span className="lane-dot" style={{ background: l.color }} aria-hidden="true" />
                      <span className="lane-title">{l.title}</span>
                      <span className="muted">{summary}</span>
                    </button>
                    <span className="lane-rule" aria-hidden="true" />
                    {!readOnly && (
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm btn-icon kcol-add"
                        aria-label={`New task in ${l.title}`}
                        onClick={() => useUi.getState().openNewTicket({ status: "todo", projectId, ...l.defaults })}
                      >
                        <Icon name="plus" small />
                      </button>
                    )}
                  </div>
                  {open &&
                    cols.map((c, i) => (
                      <Column
                        key={c.key}
                        col={c}
                        cards={per[i]}
                        countLabel={countLabel(c)}
                        lane={l}
                        laneMode={laneMode}
                        {...common}
                      />
                    ))}
                </Fragment>
              );
            })}
          </div>
        </div>
      ) : (
        <div className="board-scroll">
          <div className="board">
            {cols.map((c) => (
              <Column key={c.key} col={c} cards={cards.get(c.key) ?? []} countLabel={countLabel(c)} {...common} />
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

function WipChip({ wip, limit }: { wip: number; limit: number }) {
  if (wip < limit) return <span className="chip chip-info">In progress {wip} of {limit}</span>;
  return (
    <span className="chip chip-warn">
      In progress {wip} of {limit}
      {wip === limit ? ", at limit" : ", over limit"}
    </span>
  );
}

/** The card being dragged, shared by all columns. */
let dragging: TicketSummary | null = null;

/** Moves a card into a column. The all-projects board leaves custom columns alone. */
function moveInto(t: TicketSummary, col: BoardCol, keepColumn: boolean, position?: number) {
  return moveTicket(t, col.stage, position, keepColumn ? undefined : col.columnId);
}

/** Narrow windows: one pill per column, with counts. A card dropped on a pill moves there. */
function ColumnPills({
  cols,
  cards,
  picked,
  onPick,
  countLabel,
  readOnly,
  keepColumn,
}: {
  cols: BoardCol[];
  cards: Map<string, TicketSummary[]>;
  picked: string;
  onPick: (key: string) => void;
  countLabel: (c: BoardCol) => string;
  readOnly?: boolean;
  keepColumn: boolean;
}) {
  const [over, setOver] = useState<string | null>(null);
  return (
    <div className="status-pills" role="group" aria-label="Column">
      {cols.map((c) => {
        const cls = ["status-pill", c.key === picked ? "on" : "", over === c.key ? "over" : ""].filter(Boolean).join(" ");
        return (
          <button
            key={c.key}
            type="button"
            className={cls}
            aria-pressed={c.key === picked}
            onClick={() => onPick(c.key)}
            onDragOver={(e) => {
              if (!dragging || readOnly) return;
              e.preventDefault();
              setOver(c.key);
            }}
            onDragLeave={() => setOver(null)}
            onDrop={(e) => {
              e.preventDefault();
              setOver(null);
              const t = dragging;
              dragging = null;
              if (t && !cards.get(c.key)?.some((x) => x.id === t.id)) void moveInto(t, c, keepColumn);
            }}
          >
            <span className="dot" style={{ background: STATUS_COLOR[c.stage] }} aria-hidden="true" />
            {c.title}
            <span className="status-pill-n">{countLabel(c)}</span>
          </button>
        );
      })}
    </div>
  );
}

function Column({
  col,
  cols,
  cards,
  showProject,
  projectId,
  countLabel,
  readOnly,
  keepColumn,
  onMoved,
  lane,
  laneMode,
}: {
  col: BoardCol;
  cols: BoardCol[];
  cards: TicketSummary[];
  showProject: boolean;
  projectId?: string;
  countLabel: string;
  readOnly?: boolean;
  keepColumn: boolean;
  /** One-column board: show the column a card was moved to from the keyboard. */
  onMoved?: (key: string) => void;
  /** Swimlanes: this is the column's cell in one lane, with no header of its own. */
  lane?: Lane;
  laneMode?: LaneMode;
}) {
  const [dropIndex, setDropIndex] = useState<number | null>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const { title } = col;

  /** Where a drop at this height lands: between cards, or at the end below them. */
  function indexFor(clientY: number): number {
    const els = Array.from(listRef.current?.querySelectorAll<HTMLElement>("[data-card]") ?? []).filter(
      (el) => el.dataset.card !== dragging?.id,
    );
    const i = els.findIndex((el) => {
      const r = el.getBoundingClientRect();
      return clientY < r.top + r.height / 2;
    });
    return i === -1 ? els.length : i;
  }

  async function drop(index: number) {
    const t = dragging;
    dragging = null;
    setDropIndex(null);
    if (!t) return;
    const rest = cards.filter((c) => c.id !== t.id);
    const pos = positionAt(rest, index);
    const here = cards.some((c) => c.id === t.id);
    if (here && Math.abs(pos - t.position) < 1e-9) return;
    const moved = await moveInto(t, col, keepColumn, pos);
    if (moved && lane && laneMode && !lane.match(t)) await changeLane(t, lane, laneMode);
  }

  return (
    <section
      className={dropIndex !== null ? "kcol kcol-over" : "kcol"}
      aria-label={lane ? `${title}, ${lane.title}` : title}
      onDragOver={(e) => {
        if (!dragging || readOnly) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "move";
        setDropIndex(indexFor(e.clientY));
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDropIndex(null);
      }}
      onDrop={(e) => {
        e.preventDefault();
        void drop(indexFor(e.clientY));
      }}
    >
      {!lane && <ColumnHead col={col} countLabel={countLabel} readOnly={readOnly} projectId={projectId} />}
      <div ref={listRef} className="kcol-list">
        {cards
          .filter((c) => c.id !== dragging?.id || dropIndex === null)
          .map((c, i) => (
            <div key={c.id}>
              {dropIndex === i && <div className="drop-line" />}
              <Card t={c} cols={cols} showProject={showProject} readOnly={readOnly} keepColumn={keepColumn} onMoved={onMoved} />
            </div>
          ))}
        {dropIndex !== null && dropIndex >= cards.filter((c) => c.id !== dragging?.id).length && (
          <div className="drop-line" />
        )}
        {cards.length === 0 && dropIndex === null && !lane && <p className="kcol-empty">No tasks</p>}
      </div>
    </section>
  );
}

function ColumnHead({
  col,
  countLabel,
  readOnly,
  projectId,
}: {
  col: BoardCol;
  countLabel: string;
  readOnly?: boolean;
  projectId?: string;
}) {
  const openNewTicket = useUi((s) => s.openNewTicket);
  const { title, stage } = col;
  return (
    <div className="kcol-head">
      <span className="dot" style={{ background: STATUS_COLOR[stage] }} />
      <h2 className="kcol-title">
        {title}
      </h2>
      <span className="muted" style={{ fontSize: 12 }}>
        {countLabel}
      </span>
      {!readOnly && stage !== "done" && (
        <button
          type="button"
          className="btn btn-ghost btn-sm btn-icon kcol-add"
          aria-label={`Add task to ${title}`}
          onClick={() => openNewTicket({ status: stage, projectId, boardColumnId: col.columnId || undefined })}
        >
          <Icon name="plus" small />
        </button>
      )}
    </div>
  );
}

const LANE_FIELD: Record<LaneMode, string> = { none: "", epic: "epic", priority: "priority", type: "type" };

/** Sets the lane's field on a card dropped into it, with Undo. */
async function changeLane(t: TicketSummary, lane: Lane, mode: LaneMode) {
  try {
    await api.updateTicket(t.id, lane.patch);
    invalidateData();
  } catch (e) {
    toastError(e);
    return;
  }
  useToasts.getState().push("info", `${t.key}: ${LANE_FIELD[mode]} set to ${lane.title}`, {
    actions: [{ label: "Undo", run: () => void undoLane(t, mode) }],
  });
}

/** Puts the card back: its own lane field, column and place. */
async function undoLane(t: TicketSummary, mode: LaneMode) {
  try {
    await api.updateTicket(t.id, lanePatchOf(mode, t));
  } catch (e) {
    toastError(e);
    return;
  }
  await moveTicket(t, t.status, t.position, t.board_column_id ?? "");
  invalidateData();
}

/** How to move a card from the keyboard, with your keys. */
function moveHint(): string {
  const l = keysOf("card.left");
  const r = keysOf("card.right");
  return l && r ? ` ${keysText(l)} or ${keysText(r)} to move.` : "";
}

function Card({
  t,
  cols,
  showProject,
  readOnly,
  keepColumn,
  onMoved,
}: {
  t: TicketSummary;
  cols: BoardCol[];
  showProject: boolean;
  readOnly?: boolean;
  keepColumn: boolean;
  onMoved?: (key: string) => void;
}) {
  const go = useNav((s) => s.go);
  const due = t.due_date && !isClosed(t.status) ? dueLabel(t.due_date) : null;

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "Enter") {
      go({ name: "ticket", id: t.id });
      return;
    }
    if (readOnly) return;
    // The keys step through the board's columns, custom ones included.
    const i = cols.findIndex((c) => c.key === columnKeyOf(t, cols));
    const next = matches(e, "card.right") ? cols[i + 1] : matches(e, "card.left") ? cols[i - 1] : undefined;
    if (next) {
      e.preventDefault();
      void moveInto(t, next, keepColumn).then((moved) => {
        if (!moved || !onMoved) return;
        onMoved(next.key);
        // Keep the moved card focused in the column it went to.
        setTimeout(() => document.querySelector<HTMLElement>(`[data-card="${t.id}"]`)?.focus(), 50);
      });
    }
  }

  const where = t.board_column ? `${STATUS_LABEL[t.status]}, ${t.board_column}` : STATUS_LABEL[t.status];
  return (
    <article
      className={t.blocked ? "kcard blocked" : "kcard"}
      data-card={t.id}
      draggable={!readOnly}
      tabIndex={0}
      aria-label={`${t.key} ${t.title}. ${where}.${readOnly ? "" : moveHint()}`}
      onDragStart={(e) => {
        dragging = t;
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData("text/plain", t.key);
        startDragScroll(e.currentTarget);
      }}
      onDragEnd={() => {
        dragging = null;
      }}
      onClick={() => go({ name: "ticket", id: t.id })}
      onKeyDown={onKeyDown}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
        <span className="key" style={{ flex: 1 }}>
          {t.key}
        </span>
        {t.blocked && <span className="chip chip-bad chip-xs">Blocked</span>}
        <span className={`${typeChip(t.type)} chip-xs`}>{TYPE_LABEL[t.type]}</span>
      </div>
      <div className="kcard-title">{t.title}</div>
      <UpdatedBadge ticketId={t.id} small />
      {t.labels.length > 0 && <LabelChips labels={t.labels} small />}
      <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
        {t.estimate_minutes != null && <span className="mini mono">{formatMinutes(t.estimate_minutes)}</span>}
        {due && (
          <span className={`${due.cls} chip-xs`} title={due.title}>
            {due.text}
          </span>
        )}
        <span style={{ flex: 1 }} />
        {showProject && (
          <span className="mini">
            <span className="sqs" style={{ background: t.project_color }} />
            {t.project_name}
          </span>
        )}
      </div>
    </article>
  );
}
