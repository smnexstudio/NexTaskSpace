// A project's Releases page, one release, and its detail.
import { useEffect, useState } from "react";
import { api } from "../../api";
import type { ChecklistItem } from "../../bindings/ChecklistItem";
import type { ReleasePatch } from "../../bindings/ReleasePatch";
import type { ReleaseStatus } from "../../bindings/ReleaseStatus";
import type { ReleaseWithStats } from "../../bindings/ReleaseWithStats";
import type { TicketStatus } from "../../bindings/TicketStatus";
import { confirmDialog, promptDialog } from "../../components/Dialog";
import { EmptyState } from "../../components/EmptyState";
import { Icon } from "../../components/Icon";
import { MoreMenu } from "../../components/MoreMenu";
import { ProjectHeader } from "../../components/ProjectHeader";
import { OPEN_STATUSES, STATUS_COLOR, STATUS_LABEL, dueLabel, formatMinutes, isoDate, timeAgo } from "../../lib/format";
import { useNav } from "../../store/nav";
import { useUi } from "../../store/ui";
import { invalidateData, useReleases, useTickets } from "../../store/queries";
import { toastError } from "../../store/toast";
import { Missing, pct, useProject } from "./shared";

// ---- Releases ----

export const RELEASE_LABEL: Record<ReleaseStatus, string> = {
  planned: "Planned",
  in_progress: "In progress",
  shipped: "Shipped",
};
export const RELEASE_CHIP: Record<ReleaseStatus, string> = {
  planned: "chip",
  in_progress: "chip chip-info",
  shipped: "chip chip-ok",
};

export function ReleaseProgress({ r }: { r: ReleaseWithStats }) {
  return (
    <div style={{ marginTop: 10 }}>
      <div
        className="bar"
        role="progressbar"
        aria-label={`${r.release.name} progress`}
        aria-valuenow={Math.round((r.done / Math.max(1, r.total)) * 100)}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <span style={{ width: pct(r.done, r.total) }} />
      </div>
      <div className="muted epic-card-meta">
        <span>
          {r.done} of {r.total} tasks done
          {r.blocked > 0 ? `, ${r.blocked} blocked` : ""}
        </span>
        <span>{r.minutes_left > 0 ? `${formatMinutes(r.minutes_left)} left` : "Nothing estimated left"}</span>
      </div>
    </div>
  );
}

async function saveRelease(id: string, patch: ReleasePatch) {
  try {
    await api.updateRelease(id, patch);
    invalidateData();
  } catch (e) {
    toastError(e);
  }
}

/** Opens a release's page (Project › Releases › name). */
export function openRelease(projectId: string, releaseId: string) {
  useNav.getState().go({ name: "project", id: projectId, view: "releases", releaseId });
}

/** One release (Project › Releases › name): its details on a page of their own. */
export function ReleaseScreen({ id, releaseId }: { id: string; releaseId: string }) {
  const { p, missing } = useProject(id);
  const releases = useReleases(id);
  const r = releases.data?.find((x) => x.release.id === releaseId);
  const go = useNav((s) => s.go);
  if (missing) return <Missing />;
  if (!p) return null;
  if (releases.isSuccess && !r) {
    return (
      <div className="page">
        <EmptyState icon="release" title="Release not found">
          It may have been deleted.{" "}
          <button type="button" className="link-btn" onClick={() => go({ name: "project", id, view: "releases" })}>
            Go to Releases
          </button>
        </EmptyState>
      </div>
    );
  }
  if (!r) return null;
  return (
    <div className="page">
      <ReleaseDetail
        r={r}
        projectId={id}
        openTicket={(ticketId) => go({ name: "ticket", id: ticketId })}
        onDeleted={() => go({ name: "project", id, view: "releases" })}
      />
    </div>
  );
}

export function ReleasesScreen({ id }: { id: string }) {
  const { p, missing } = useProject(id);
  const releases = useReleases(id).data ?? [];
  const [show, setShow] = useState<"open" | "shipped">("open");
  if (missing) return <Missing />;
  if (!p) return null;
  const isShipped = (r: ReleaseWithStats) => r.release.status === "shipped";
  const shown = releases.filter((r) => isShipped(r) === (show === "shipped"));
  const n = (s: "open" | "shipped") => releases.filter((r) => isShipped(r) === (s === "shipped")).length;

  async function create() {
    const name = await promptDialog({
      title: "New release",
      label: "Name, such as 1.2 or Spring update",
      confirmLabel: "Create release",
      maxLength: 60,
    });
    if (!name?.trim()) return;
    try {
      const r = await api.createRelease({ project_id: id, name: name.trim() });
      invalidateData();
      setShow("open");
      openRelease(id, r.id);
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <div className="page">
      <ProjectHeader p={p} view="releases" />
      <div className="epics-bar">
        <p className="muted" style={{ margin: 0, fontSize: 13 }}>
          A release groups the tasks that ship together, with a due date and a checklist.
        </p>
        {p.project.status !== "archived" && (
          <button type="button" className="btn btn-primary btn-sm" onClick={() => void create()}>
            <Icon name="plus" small />
            New release
          </button>
        )}
      </div>
      {releases.length === 0 ? (
        <section className="card">
          <EmptyState icon="release" title="No releases yet">
            Create one, then add tasks to it from its page or from a task&apos;s Release field.
          </EmptyState>
        </section>
      ) : (
        <>
          <div className="seg" role="group" aria-label="Release status" style={{ alignSelf: "flex-start" }}>
            {(["open", "shipped"] as const).map((s) => (
              <button key={s} type="button" className={show === s ? "on" : ""} aria-pressed={show === s} onClick={() => setShow(s)}>
                {s === "open" ? "Active and upcoming" : "Shipped"} {n(s)}
              </button>
            ))}
          </div>
          {shown.length === 0 ? (
            <section className="card">
              <EmptyState icon="release" title={show === "open" ? "Nothing planned" : "Nothing shipped yet"}>
                {show === "open"
                  ? "Every release here has shipped. Create one for what comes next."
                  : "Set a release to Shipped when it goes out. It moves here."}
              </EmptyState>
            </section>
          ) : (
            <ul className="release-grid" aria-label="Releases">
              {shown.map((r) => {
                const due = r.release.due_date ? dueLabel(r.release.due_date) : null;
                return (
                  <li key={r.release.id}>
                    <button
                      type="button"
                      className="card card-pad release-card"
                      aria-label={`${r.release.name}, ${RELEASE_LABEL[r.release.status]}`}
                      onClick={() => openRelease(id, r.release.id)}
                    >
                      <span className="release-row-head">
                        <strong className="release-card-name">{r.release.name}</strong>
                        <span className={RELEASE_CHIP[r.release.status]}>{RELEASE_LABEL[r.release.status]}</span>
                      </span>
                      <ReleaseProgress r={r} />
                      <span className="muted release-card-foot">
                        {r.release.status === "shipped"
                          ? r.release.shipped_at
                            ? `Shipped ${timeAgo(r.release.shipped_at)}`
                            : "Shipped"
                          : due
                            ? due.text
                            : "No due date"}
                        <span style={{ flex: 1 }} />
                        {r.release.checklist.length > 0 &&
                          `Checklist ${r.release.checklist.filter((c) => c.done).length}/${r.release.checklist.length}`}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </>
      )}
    </div>
  );
}

/** Stages a release's tasks are grouped by on its page, furthest along first. */
const RELEASE_GROUPS: TicketStatus[] = ["in_progress", "review", "todo", "backlog", "inbox", "done", "cancelled"];

/** The page's one main button: the release's next status. */
const NEXT_STEP: Record<ReleaseStatus, { label: string; to: ReleaseStatus; icon?: "check" | "undo" }> = {
  planned: { label: "Start release", to: "in_progress" },
  in_progress: { label: "Mark shipped", to: "shipped", icon: "check" },
  shipped: { label: "Reopen", to: "in_progress", icon: "undo" },
};

/** "in 22 days", "tomorrow", "3 days overdue". */
function dueFromNow(due: string, today = isoDate()): { text: string; late: boolean } {
  const days = Math.round(
    (new Date(`${due}T00:00:00`).getTime() - new Date(`${today}T00:00:00`).getTime()) / 86_400_000,
  );
  if (days > 1) return { text: `in ${days} days`, late: false };
  if (days === 1) return { text: "tomorrow", late: false };
  if (days === 0) return { text: "today", late: false };
  if (days === -1) return { text: "1 day overdue", late: true };
  return { text: `${-days} days overdue`, late: true };
}

/**
 * A release's page body: heading with its next step, a summary strip, its
 * tasks grouped by stage, and Details, Checklist and Notes beside them.
 */
export function ReleaseDetail({
  r,
  projectId,
  openTicket,
  onDeleted,
}: {
  r: ReleaseWithStats;
  projectId: string;
  openTicket: (id: string) => void;
  onDeleted: () => void;
}) {
  const rel = r.release;
  const inRelease = useTickets({ project_ids: [projectId], release_ids: [rel.id] }).data ?? [];
  const inHistory = useTickets({ project_ids: [projectId], release_ids: [rel.id], archived: true }).data ?? [];
  const candidates = (useTickets({ project_ids: [projectId], statuses: [...OPEN_STATUSES] }).data ?? []).filter(
    (t) => t.release_id !== rel.id,
  );
  const tasks = [...inRelease, ...inHistory];
  const counted = tasks.filter((t) => t.status !== "cancelled");
  const [notes, setNotes] = useState(rel.notes);
  useEffect(() => setNotes(rel.notes), [rel.notes]);
  const [newItem, setNewItem] = useState("");
  // Shown at once; the saved list replaces it when it comes back.
  const [checklist, setLocalChecklist] = useState(rel.checklist);
  useEffect(() => setLocalChecklist(rel.checklist), [rel.checklist]);
  const checked = checklist.filter((c) => c.done).length;

  const setChecklist = (next: ChecklistItem[]) => {
    setLocalChecklist(next);
    void saveRelease(rel.id, { checklist: next });
  };
  const setRelease = async (ticketId: string, releaseId: string | null) => {
    try {
      await api.updateTicket(ticketId, { release_id: releaseId });
      invalidateData();
    } catch (e) {
      toastError(e);
    }
  };
  const rename = async () => {
    const name = await promptDialog({ title: "Rename release", label: "Name", confirmLabel: "Save", initial: rel.name, maxLength: 60 });
    if (name?.trim()) void saveRelease(rel.id, { name: name.trim() });
  };
  const remove = async () => {
    const ok = await confirmDialog({
      title: `Delete ${rel.name}?`,
      body: "Its tasks stay in the project, without a release.",
      confirmLabel: "Delete release",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteRelease(rel.id);
      invalidateData();
      onDeleted();
    } catch (e) {
      toastError(e);
    }
  };
  const next = NEXT_STEP[rel.status];
  const advance = async () => {
    if (next.to === "shipped") {
      const open = r.total - r.done;
      const steps = checklist.length - checked;
      if (open > 0 || steps > 0) {
        const left = [
          open > 0 && `${open} ${open === 1 ? "task isn't" : "tasks aren't"} done`,
          steps > 0 && `${steps} checklist ${steps === 1 ? "step is" : "steps are"} open`,
        ]
          .filter(Boolean)
          .join(" and ");
        const ok = await confirmDialog({
          title: `Ship ${rel.name} anyway?`,
          body: `${left.charAt(0).toUpperCase()}${left.slice(1)}.`,
          confirmLabel: "Mark shipped",
        });
        if (!ok) return;
      }
    }
    void saveRelease(rel.id, { status: next.to });
  };
  const due = rel.due_date ? dueFromNow(rel.due_date) : null;
  const dueLong = rel.due_date
    ? new Date(`${rel.due_date}T00:00:00`).toLocaleDateString(undefined, {
        weekday: "short",
        day: "numeric",
        month: "short",
        year: "numeric",
      })
    : null;

  return (
    <section className="release-page-body" aria-label={rel.name}>
      <div className="page-head">
        <div style={{ minWidth: 0 }}>
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <h1 className="page-title">{rel.name}</h1>
            <span className={RELEASE_CHIP[rel.status]}>{RELEASE_LABEL[rel.status]}</span>
          </div>
          <p className="page-sub muted release-due-line">
            {rel.status === "shipped" && rel.shipped_at ? (
              <>Shipped {timeAgo(rel.shipped_at)}</>
            ) : dueLong && due ? (
              <>
                Due {dueLong} · <span className={due.late ? "release-late" : undefined}>{due.text}</span>
              </>
            ) : (
              "No due date"
            )}
          </p>
        </div>
        <div className="release-head-actions">
          <MoreMenu
            label={`More actions for ${rel.name}`}
            items={[
              { label: "Rename…", run: () => void rename() },
              { label: "Delete release…", run: () => void remove(), danger: true },
            ]}
          />
          <button
            type="button"
            className={`btn btn-sm release-next${rel.status === "shipped" ? "" : " btn-primary"}`}
            onClick={() => void advance()}
          >
            {next.icon && <Icon name={next.icon} small />}
            {next.label}
          </button>
        </div>
      </div>

      <section className="card release-summary" aria-label="Progress">
        <dl className="release-stats">
          <div>
            <dt className="section-label">Done</dt>
            <dd>
              {r.done} <small>of {r.total} tasks</small>
            </dd>
          </div>
          <div>
            <dt className="section-label">Blocked</dt>
            <dd className={r.blocked > 0 ? "release-late" : undefined}>
              {r.blocked} <small>{r.blocked === 1 ? "task" : "tasks"}</small>
            </dd>
          </div>
          <div>
            <dt className="section-label">Estimated left</dt>
            <dd>{r.minutes_left > 0 ? formatMinutes(r.minutes_left) : <small>None</small>}</dd>
          </div>
          <div>
            <dt className="section-label">Checklist</dt>
            <dd>
              {checked} <small>of {checklist.length}</small>
            </dd>
          </div>
        </dl>
        <div className="release-stagebar">
          <div
            className="bar release-stack"
            role="progressbar"
            aria-label={`${rel.name} progress`}
            aria-valuenow={Math.round((r.done / Math.max(1, r.total)) * 100)}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            {RELEASE_GROUPS.filter((s) => s !== "cancelled").map((s) => {
              const n = counted.filter((t) => t.status === s).length;
              return n > 0 ? <span key={s} style={{ width: pct(n, counted.length), background: STATUS_COLOR[s] }} /> : null;
            })}
          </div>
          <div className="release-legend muted">
            {RELEASE_GROUPS.filter((s) => s !== "cancelled" && s !== "inbox").map((s) => (
              <span key={s}>
                <span className="dot" style={{ background: STATUS_COLOR[s] }} aria-hidden="true" />
                {STATUS_LABEL[s]} {counted.filter((t) => t.status === s).length}
              </span>
            ))}
          </div>
        </div>
      </section>

      <div className="release-layout">
        <section className="card release-tasks-card" aria-labelledby="rel-tasks-h">
          <div className="release-card-head">
            <h2 id="rel-tasks-h" className="card-title">
              Tasks <span className="faint" style={{ fontWeight: 400 }}>{tasks.length}</span>
            </h2>
            <span style={{ flex: 1 }} />
            {candidates.length > 0 && (
              <select
                className="filter-select release-add-task"
                aria-label="Add a task"
                value=""
                onChange={(e) => e.target.value && void setRelease(e.target.value, rel.id)}
              >
                <option value="">Add a task…</option>
                {candidates.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.key} {t.title}
                  </option>
                ))}
              </select>
            )}
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => useUi.getState().openNewTicket({ projectId, releaseId: rel.id })}
            >
              <Icon name="plus" small />
              New task
            </button>
          </div>
          {tasks.length === 0 ? (
            <EmptyState icon="release" title="No tasks in this release">
              Add an existing task, or create a new one here.
            </EmptyState>
          ) : (
            RELEASE_GROUPS.map((s) => {
              const group = tasks.filter((t) => t.status === s);
              if (group.length === 0) return null;
              return (
                <div key={s} className="release-group" role="group" aria-labelledby={`rg-${s}`}>
                  <h3 id={`rg-${s}`} className="release-group-title">
                    <span className="dot" style={{ background: STATUS_COLOR[s] }} aria-hidden="true" />
                    {STATUS_LABEL[s]}
                    <span className="faint" style={{ fontWeight: 400 }}>
                      {group.length}
                    </span>
                  </h3>
                  <ul className="release-tasks">
                    {group.map((t) => (
                      <li key={t.id} className={t.blocked ? "is-blocked" : undefined}>
                        <span className="key">{t.key}</span>
                        <button type="button" className="link-btn release-task-title" onClick={() => openTicket(t.id)}>
                          {t.title}
                        </button>
                        {(t.blocked || t.archived_at || t.estimate_minutes != null) && (
                          <span className="release-task-meta">
                            {t.blocked && <span className="chip chip-bad chip-xs">Blocked</span>}
                            {t.archived_at && <span className="chip chip-xs">In History</span>}
                            {t.estimate_minutes != null && (
                              <span className="mono faint release-est">{formatMinutes(t.estimate_minutes)}</span>
                            )}
                          </span>
                        )}
                        <button
                          type="button"
                          className="icon-btn release-remove"
                          aria-label={`Remove ${t.key} from ${rel.name}`}
                          onClick={() => void setRelease(t.id, null)}
                        >
                          <Icon name="close" small />
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
              );
            })
          )}
        </section>

        <div className="release-aside">
          <section className="card" aria-labelledby="rel-details-h">
            <div className="release-card-head">
              <h2 id="rel-details-h" className="card-title">
                Details
              </h2>
            </div>
            <div className="release-props">
              <label className="muted" htmlFor="rel-status">
                Status
              </label>
              <select
                id="rel-status"
                className="filter-select"
                value={rel.status}
                onChange={(e) => void saveRelease(rel.id, { status: e.target.value as ReleaseStatus })}
              >
                {(["planned", "in_progress", "shipped"] as ReleaseStatus[]).map((s) => (
                  <option key={s} value={s}>
                    {RELEASE_LABEL[s]}
                  </option>
                ))}
              </select>
              <label className="muted" htmlFor="rel-due">
                Due
              </label>
              <input
                id="rel-due"
                type="date"
                className="filter-select"
                value={rel.due_date ?? ""}
                onChange={(e) => void saveRelease(rel.id, { due_date: e.target.value })}
              />
              <span className="muted">Shipped</span>
              <span className={rel.shipped_at ? undefined : "faint"}>{rel.shipped_at ? timeAgo(rel.shipped_at) : "Not yet"}</span>
            </div>
          </section>

          <section className="card" aria-labelledby="rel-check-h">
            <div className="release-card-head">
              <h2 id="rel-check-h" className="card-title">
                Checklist{" "}
                <span className="faint" style={{ fontWeight: 400 }}>
                  {checked} of {checklist.length}
                </span>
              </h2>
            </div>
            <ul className="release-checklist">
              {checklist.map((c, i) => (
                <li key={i}>
                  <label>
                    <input
                      type="checkbox"
                      checked={c.done}
                      onChange={() => setChecklist(checklist.map((x, j) => (j === i ? { ...x, done: !x.done } : x)))}
                    />
                    <span className={c.done ? "faint" : undefined} style={c.done ? { textDecoration: "line-through" } : undefined}>
                      {c.text}
                    </span>
                  </label>
                  <button
                    type="button"
                    className="icon-btn release-remove"
                    aria-label={`Remove “${c.text}”`}
                    onClick={() => setChecklist(checklist.filter((_, j) => j !== i))}
                  >
                    <Icon name="close" small />
                  </button>
                </li>
              ))}
            </ul>
            <form
              className="release-add"
              onSubmit={(e) => {
                e.preventDefault();
                if (!newItem.trim()) return;
                setChecklist([...checklist, { text: newItem.trim(), done: false }]);
                setNewItem("");
              }}
            >
              <input
                className="input"
                aria-label="New checklist item"
                placeholder="Add a step"
                maxLength={120}
                value={newItem}
                onChange={(e) => setNewItem(e.target.value)}
              />
              <button type="submit" className="btn btn-sm" disabled={!newItem.trim()}>
                Add
              </button>
            </form>
          </section>

          <section className="card release-notes-card" aria-labelledby="rel-notes-h">
            <div className="release-card-head">
              <h2 id="rel-notes-h" className="card-title">
                <label htmlFor="rel-notes">Notes</label>
              </h2>
            </div>
            <textarea
              id="rel-notes"
              className="input"
              rows={5}
              maxLength={5000}
              placeholder="What changes for people using it, in a few lines"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              onBlur={() => notes !== rel.notes && void saveRelease(rel.id, { notes })}
            />
          </section>
        </div>
      </div>
    </section>
  );
}
