// Task lists: "All tasks", and a project's Backlog, which lists only
// unfinished tasks (done ones are on the board's Done column and in History).
import { useState } from "react";
import type { DueFilter } from "../bindings/DueFilter";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketSummary } from "../bindings/TicketSummary";
import { EmptyState } from "../components/EmptyState";
import { FilterBar, NO_FILTERS, toTicketFilter, type Filters } from "../components/FilterBar";
import { ProjectHeader } from "../components/ProjectHeader";
import { TicketTable } from "../components/TicketTable";
import { OPEN_STATUSES } from "../lib/format";
import { moveTicket } from "../lib/moves";
import { useNav } from "../store/nav";
import { useProjects, useTickets } from "../store/queries";
import { useUi } from "../store/ui";

type Scope = "open" | "done" | "all";
const SCOPE_STATUSES: Record<Scope, TicketStatus[] | undefined> = {
  open: OPEN_STATUSES,
  done: ["done", "cancelled"],
  all: undefined,
};

export function ListScreen({ projectId, epicId, due }: { projectId?: string; epicId?: string; due?: DueFilter }) {
  const projects = useProjects();
  const go = useNav((s) => s.go);
  const openNewTicket = useUi((s) => s.openNewTicket);
  // Today's Overdue and Due this week counts open this across active projects.
  const [filters, setFilters] = useState<Filters>({ ...NO_FILTERS, epicId: epicId ?? "", due: due ?? "" });
  const activeOnly = !projectId && !!due && !filters.projectId;
  const [scope, setScope] = useState<Scope>("open");
  const p = projectId ? projects.data?.find((x) => x.project.id === projectId) : undefined;
  const readOnly = p?.project.status === "archived";

  // A project's Backlog: unfinished tasks, narrowed by the Status filter.
  const picked = filters.status && filters.status !== "blocked" ? [filters.status] : OPEN_STATUSES;
  const statuses = projectId ? picked : SCOPE_STATUSES[scope];
  const base = toTicketFilter(projectId ? { ...filters, projectId } : filters);
  const tickets = useTickets({ ...base, statuses, active_projects_only: activeOnly || undefined });
  const rows = (tickets.data ?? []).filter((t) => filters.status !== "blocked" || t.blocked);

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

  /** Puts a not-started task on the board, in Ready. */
  const ready = readOnly ? undefined : (t: TicketSummary) => void moveTicket(t, "todo");

  return (
    <div className="page">
      {p ? (
        <ProjectHeader p={p} view="list" />
      ) : (
        <div className="page-head">
          <h1 className="page-title">All tasks</h1>
        </div>
      )}
      <FilterBar
        value={filters}
        onChange={setFilters}
        showProject={!projectId}
        epicsOf={projectId}
        statuses={projectId ? OPEN_STATUSES : undefined}
      >
        {!projectId && (
          <div className="seg" role="group" aria-label="Show">
            {(["open", "done", "all"] as Scope[]).map((s) => (
              <button
                key={s}
                type="button"
                className={scope === s ? "on" : ""}
                aria-pressed={scope === s}
                onClick={() => setScope(s)}
              >
                {s === "open" ? "Open" : s === "done" ? "Done" : "All"}
              </button>
            ))}
          </div>
        )}
      </FilterBar>
      <section className="card" style={{ overflow: "hidden" }}>
        {tickets.data && rows.length === 0 ? (
          <EmptyState icon="backlog" title={!projectId && scope === "done" ? "Nothing done yet" : "No tasks here"}>
            {readOnly ? (
              "This project is archived."
            ) : (
              <>
                <button
                  type="button"
                  className="link-btn"
                  onClick={() => openNewTicket(projectId ? { projectId } : undefined)}
                >
                  Create a task
                </button>{" "}
                or change the filters.
              </>
            )}
          </EmptyState>
        ) : (
          <TicketTable tickets={rows} showProject={!projectId} onReady={projectId ? ready : undefined} />
        )}
      </section>
    </div>
  );
}
