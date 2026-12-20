// Ticket rows in the option G table style (.gt). Titles stay on one line,
// with up to two labels after them; Priority, Status, Estimate and Due sort
// on click.
import { useState } from "react";
import type { TicketSummary } from "../bindings/TicketSummary";
import {
  PRIORITIES,
  PRIORITY_COLOR,
  PRIORITY_LABEL,
  SETTABLE_STATUSES,
  STATUS_LABEL,
  TYPE_LABEL,
  dueLabel,
  isClosed,
  formatMinutes,
  statusChip,
  typeChip,
} from "../lib/format";
import { useNav } from "../store/nav";
import { LabelChips } from "./LabelChip";
import { EmptyState } from "./EmptyState";

type SortKey = "priority" | "status" | "estimate" | "due";
type Sort = { key: SortKey; dir: 1 | -1 } | null;

const SORT_LABEL: Record<SortKey, string> = { priority: "Priority", status: "Status", estimate: "Estimate", due: "Due" };

/** A comparable value per column. Empty estimates and dates sort last. */
function sortValue(t: TicketSummary, key: SortKey): number | string | null {
  switch (key) {
    case "priority":
      return PRIORITIES.indexOf(t.priority);
    case "status":
      return SETTABLE_STATUSES.indexOf(t.status);
    case "estimate":
      return t.estimate_minutes ?? null;
    case "due":
      return t.due_date ?? null;
  }
}

function sorted(tickets: TicketSummary[], sort: Sort): TicketSummary[] {
  if (!sort) return tickets;
  return [...tickets].sort((a, b) => {
    const x = sortValue(a, sort.key);
    const y = sortValue(b, sort.key);
    if (x === y) return 0;
    if (x === null) return 1;
    if (y === null) return -1;
    return (x < y ? -1 : 1) * sort.dir;
  });
}

export function TicketTable({
  tickets,
  showProject = true,
  empty,
  onReady,
}: {
  tickets: TicketSummary[];
  showProject?: boolean;
  empty?: { title: string; text: string };
  /** Shows a Ready button on not-started rows, which puts the task on the board. */
  onReady?: (t: TicketSummary) => void;
}) {
  const go = useNav((s) => s.go);
  // No sort keeps the order the list arrives in (the board order).
  const [sort, setSort] = useState<Sort>(null);
  const cols =
    (showProject
      ? "84px minmax(0, 1fr) 140px 88px 96px 110px 84px 140px"
      : "84px minmax(0, 1fr) 88px 96px 110px 84px 140px") + (onReady ? " 76px" : "");
  if (tickets.length === 0 && empty) {
    return (
      <EmptyState icon="backlog" title={empty.title}>
        {empty.text}
      </EmptyState>
    );
  }

  /** First click sorts ascending, the second descending, the third clears. */
  function cycle(key: SortKey) {
    setSort((s) => (s?.key !== key ? { key, dir: 1 } : s.dir === 1 ? { key, dir: -1 } : null));
  }

  function SortHead({ k }: { k: SortKey }) {
    const dir = sort?.key === k ? sort.dir : 0;
    return (
      <span role="columnheader" aria-sort={dir === 1 ? "ascending" : dir === -1 ? "descending" : "none"}>
        <button type="button" className={dir ? "sort-btn is-on" : "sort-btn"} onClick={() => cycle(k)}>
          {SORT_LABEL[k]}
          <span aria-hidden="true">{dir === 1 ? " ↑" : dir === -1 ? " ↓" : ""}</span>
        </button>
      </span>
    );
  }

  return (
    <div className="gt gt-wide" role="table" aria-label="Tasks">
      <div className="gt-row gt-head" role="row" style={{ ["--cols" as string]: cols }}>
        <span role="columnheader">Key</span>
        <span role="columnheader">Title</span>
        {showProject && <span role="columnheader">Project</span>}
        <span role="columnheader">Type</span>
        <SortHead k="priority" />
        <SortHead k="status" />
        <SortHead k="estimate" />
        <SortHead k="due" />
        {onReady && (
          <span role="columnheader">
            <span className="sr-only">Actions</span>
          </span>
        )}
      </div>
      {sorted(tickets, sort).map((t) => {
        const due = t.due_date && !isClosed(t.status) ? dueLabel(t.due_date) : null;
        return (
          <div key={t.id} className="gt-row gt-click" role="row" style={{ ["--cols" as string]: cols }}>
            <span role="cell" className="key">
              {t.key}
            </span>
            <span role="cell" className="gt-title gt-title-line">
              <button type="button" className="link-btn" title={t.title} onClick={() => go({ name: "ticket", id: t.id })}>
                {t.title}
              </button>
              {t.blocked && <span className="chip chip-bad chip-xs">Blocked</span>}
              <LabelChips labels={t.labels} max={t.blocked ? 1 : 2} small />
            </span>
            {showProject && (
              <span role="cell" className="cell-project">
                <span className="sqs" style={{ background: t.project_color }} />
                {t.project_name}
              </span>
            )}
            <span role="cell">
              <span className={typeChip(t.type)}>{TYPE_LABEL[t.type]}</span>
            </span>
            <span role="cell" style={{ color: PRIORITY_COLOR[t.priority], fontWeight: 500 }}>
              {PRIORITY_LABEL[t.priority]}
            </span>
            <span role="cell">
              <span className={statusChip(t.status)}>{STATUS_LABEL[t.status]}</span>
            </span>
            <span role="cell" className="mono muted" style={{ fontSize: 12 }}>
              {formatMinutes(t.estimate_minutes)}
            </span>
            <span role="cell">
              {due && (
                <span className={`${due.cls} chip-fit`} title={due.title}>
                  {due.text}
                </span>
              )}
            </span>
            {onReady && (
              <span role="cell">
                {t.status === "backlog" && (
                  <button
                    type="button"
                    className="btn btn-sm"
                    aria-label={`Move ${t.key} to Ready`}
                    onClick={() => onReady(t)}
                  >
                    Ready
                  </button>
                )}
              </span>
            )}
          </div>
        );
      })}
    </div>
  );
}
