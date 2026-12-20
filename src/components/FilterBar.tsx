// Filters for boards and lists: project, epic, type, priority, status, label, due.
import type { DueFilter } from "../bindings/DueFilter";
import type { Priority } from "../bindings/Priority";
import type { TicketFilter } from "../bindings/TicketFilter";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketType } from "../bindings/TicketType";
import { PRIORITIES, PRIORITY_LABEL, STATUS_LABEL, TYPES, TYPE_LABEL } from "../lib/format";
import { useEpics, useLabels, useProjects } from "../store/queries";

export type Filters = {
  projectId: string;
  type: TicketType | "";
  priority: Priority | "";
  labelId: string;
  epicId: string;
  due: DueFilter | "";
  /** A status, or "blocked" for blocked tasks of any status. Only where the bar offers it. */
  status: TicketStatus | "blocked" | "";
};

export const NO_FILTERS: Filters = { projectId: "", type: "", priority: "", labelId: "", epicId: "", due: "", status: "" };

export const DUE_FILTER_LABEL: Record<DueFilter, string> = {
  overdue: "Overdue",
  week: "Due this week",
  has_date: "Has a due date",
  no_date: "No due date",
};

export function toTicketFilter(f: Filters): TicketFilter {
  return {
    project_ids: f.projectId ? [f.projectId] : undefined,
    types: f.type ? [f.type] : undefined,
    priorities: f.priority ? [f.priority] : undefined,
    label_ids: f.labelId ? [f.labelId] : undefined,
    epic_ids: f.epicId ? [f.epicId] : undefined,
    due: f.due || undefined,
  };
}

/** A filter that is set is tinted, so it reads differently from "Any". */
const setCls = (v: string) => (v ? "filter-select is-set" : "filter-select");

export function FilterBar({
  value,
  onChange,
  showProject,
  epicsOf,
  statuses,
  children,
}: {
  value: Filters;
  onChange: (f: Filters) => void;
  showProject: boolean;
  /** Offer an epic filter for this project. */
  epicsOf?: string;
  /** Offer a status filter with these statuses (and Blocked). */
  statuses?: TicketStatus[];
  children?: React.ReactNode;
}) {
  const projects = (useProjects().data ?? []).filter((p) => p.project.status === "active");
  // Labels belong to a project: that project's, or every active project's
  // grouped by project.
  const scope = epicsOf || value.projectId || undefined;
  const labels = useLabels(scope).data ?? [];
  const groups = scope
    ? [{ id: scope, name: "", labels }]
    : projects
        .map((p) => ({ id: p.project.id, name: p.project.name, labels: labels.filter((l) => l.project_id === p.project.id) }))
        .filter((g) => g.labels.length > 0);
  const epics = useEpics(epicsOf).data ?? [];
  const any = value.projectId || value.type || value.priority || value.labelId || value.epicId || value.due || value.status;
  return (
    <div className="filters" role="group" aria-label="Filters">
      {showProject && (
        <select
          className={setCls(value.projectId)}
          aria-label="Project"
          value={value.projectId}
          onChange={(e) => onChange({ ...value, projectId: e.target.value, labelId: "" })}
        >
          <option value="">All projects</option>
          {projects.map((p) => (
            <option key={p.project.id} value={p.project.id}>
              {p.project.name}
            </option>
          ))}
        </select>
      )}
      {epicsOf && epics.length > 0 && (
        <select
          className={setCls(value.epicId)}
          aria-label="Epic"
          value={value.epicId}
          onChange={(e) => onChange({ ...value, epicId: e.target.value })}
        >
          <option value="">Any epic</option>
          {epics.map((ep) => (
            <option key={ep.id} value={ep.id}>
              {ep.title}
            </option>
          ))}
        </select>
      )}
      <select
        className={setCls(value.type)}
        aria-label="Type"
        value={value.type}
        onChange={(e) => onChange({ ...value, type: e.target.value as TicketType | "" })}
      >
        <option value="">Any type</option>
        {TYPES.map((t) => (
          <option key={t} value={t}>
            {TYPE_LABEL[t]}
          </option>
        ))}
      </select>
      <select
        className={setCls(value.priority)}
        aria-label="Priority"
        value={value.priority}
        onChange={(e) => onChange({ ...value, priority: e.target.value as Priority | "" })}
      >
        <option value="">Any priority</option>
        {PRIORITIES.map((p) => (
          <option key={p} value={p}>
            {PRIORITY_LABEL[p]}
          </option>
        ))}
      </select>
      {statuses && (
        <select
          className={setCls(value.status)}
          aria-label="Status"
          value={value.status}
          onChange={(e) => onChange({ ...value, status: e.target.value as Filters["status"] })}
        >
          <option value="">Any status</option>
          {statuses.map((s) => (
            <option key={s} value={s}>
              {STATUS_LABEL[s]}
            </option>
          ))}
          <option value="blocked">Blocked</option>
        </select>
      )}
      <select
        className={setCls(value.labelId)}
        aria-label="Label"
        value={value.labelId}
        onChange={(e) => onChange({ ...value, labelId: e.target.value })}
      >
        <option value="">Any label</option>
        {groups.map((g) =>
          g.name ? (
            <optgroup key={g.id} label={g.name}>
              {g.labels.map((l) => (
                <option key={l.id} value={l.id}>
                  {l.name}
                </option>
              ))}
            </optgroup>
          ) : (
            g.labels.map((l) => (
              <option key={l.id} value={l.id}>
                {l.name}
              </option>
            ))
          ),
        )}
      </select>
      <select
        className={setCls(value.due)}
        aria-label="Due"
        value={value.due}
        onChange={(e) => onChange({ ...value, due: e.target.value as DueFilter | "" })}
      >
        <option value="">Any due date</option>
        {(Object.keys(DUE_FILTER_LABEL) as DueFilter[]).map((d) => (
          <option key={d} value={d}>
            {DUE_FILTER_LABEL[d]}
          </option>
        ))}
      </select>
      {any && (
        <button type="button" className="btn btn-sm btn-ghost" onClick={() => onChange(NO_FILTERS)}>
          Clear filters
        </button>
      )}
      <span style={{ flex: 1 }} />
      {children}
    </div>
  );
}
