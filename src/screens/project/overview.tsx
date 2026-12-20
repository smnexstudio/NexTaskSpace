// A project's Overview page.
import { api } from "../../api";
import type { ReleaseWithStats } from "../../bindings/ReleaseWithStats";
import { ProjectHeader } from "../../components/ProjectHeader";
import { STATUS_LABEL, agentName, dueLabel, formatMinutes, statusChip, timeAgo } from "../../lib/format";
import { useNav } from "../../store/nav";
import { useUi } from "../../store/ui";
import { invalidateData, useProjectOverview } from "../../store/queries";
import { toastError, useToasts } from "../../store/toast";
import { Missing, pct, useProject, withoutKey } from "./shared";
import { RELEASE_CHIP, RELEASE_LABEL, ReleaseProgress } from "./releases";

// ---- Overview ----

export function ProjectOverviewScreen({ id }: { id: string }) {
  const { p, missing } = useProject(id);
  const o = useProjectOverview(id).data;
  const go = useNav((s) => s.go);
  if (missing) return <Missing />;
  if (!p) return null;

  type Stat = { label: string; value: number; note: string; tone?: string; onClick?: () => void; hint?: string };
  const stats: Stat[] = o
    ? [
        {
          label: "In progress",
          value: o.in_progress,
          // Only this project's numbers here; the global WIP count is on Today.
          note: "in this project",
        },
        {
          label: "Ready",
          value: o.ready,
          note: o.ready_minutes > 0 ? `${formatMinutes(o.ready_minutes)} estimated` : "Nothing estimated",
        },
        {
          label: "Blocked",
          value: o.blocked,
          note: o.blocked_example
            ? `${o.blocked_example}${o.blocked > 1 ? ` and ${o.blocked - 1} more` : ""} waiting`
            : "Nothing blocked",
        },
        {
          label: "Overdue",
          value: o.overdue,
          note: o.due_this_week > 0 ? `${o.due_this_week} due this week` : "Nothing else due this week",
          tone: o.overdue > 0 ? "var(--bad)" : undefined,
          onClick: () => go({ name: "project", id, view: "list", due: o.overdue > 0 ? "overdue" : "week" }),
          hint: o.overdue > 0 ? "Show overdue tasks" : "Show tasks due this week",
        },
        { label: "Done this week", value: o.done_this_week, note: "Moves to History on Monday" },
      ]
    : [];

  return (
    <div className="page">
      <ProjectHeader p={p} view="overview" />
      <div className="overview-stats">
        {stats.map((s) => (
          <div key={s.label} className="card card-pad overview-stat">
            <div className="stat-label">{s.label}</div>
            <div className="overview-stat-value" style={s.tone ? { color: s.tone } : undefined}>
              {s.value}
            </div>
            <div className="muted" style={{ fontSize: 12 }}>
              {s.onClick && (s.value > 0 || s.note.includes("due")) ? (
                <button type="button" className="link-btn" onClick={s.onClick} title={s.hint}>
                  {s.note}
                </button>
              ) : (
                s.note
              )}
            </div>
          </div>
        ))}
      </div>
      <div className="overview-cols">
        <div className="overview-main">
          <NextActionCard o={o} projectId={id} />
          {o?.next_release && <NextReleaseCard r={o.next_release} projectId={id} />}
          <section className="card" aria-labelledby="ov-epics" style={{ overflow: "hidden" }}>
            <div className="row" style={{ borderTop: 0 }}>
              <h2 id="ov-epics" className="card-title">
                Epics
              </h2>
              <button type="button" className="link-btn" onClick={() => go({ name: "project", id, view: "epics" })}>
                All epics
              </button>
            </div>
            {o && o.epics.filter((e) => e.epic.status === "active").length === 0 && (
              <p className="row muted">No active epics. Group related tasks under an epic to see their progress here.</p>
            )}
            {o?.epics
              .filter((e) => e.epic.status === "active")
              .map((e) => (
                <div key={e.epic.id} className="row overview-epic">
                  <span className="dot" style={{ background: e.epic.color }} aria-hidden="true" />
                  <button
                    type="button"
                    className="link-btn overview-epic-name"
                    onClick={() => go({ name: "project", id, view: "epics", epicId: e.epic.id })}
                  >
                    {e.epic.title}
                  </button>
                  <div
                    className="bar"
                    role="progressbar"
                    aria-label={`${e.epic.title} progress`}
                    aria-valuenow={Math.round((e.done / Math.max(1, e.total)) * 100)}
                    aria-valuemin={0}
                    aria-valuemax={100}
                  >
                    <span style={{ width: pct(e.done, e.total), background: e.epic.color }} />
                  </div>
                  <span className="muted mono overview-epic-of">
                    {e.done} of {e.total}
                  </span>
                </div>
              ))}
          </section>
        </div>
        <section className="card card-pad overview-aside" aria-labelledby="ov-activity">
          <h2 id="ov-activity" className="card-title">
            Recent activity
          </h2>
          {o && o.activity.length === 0 && <p className="muted" style={{ fontSize: 13 }}>Nothing yet.</p>}
          <ul className="overview-activity">
            {o?.activity.map((a) => (
              <li key={a.id}>
                <span className="key">{a.ticket_key ?? ""}</span>
                <span style={{ flex: 1, minWidth: 0 }}>
                  {agentName(a.actor)} {withoutKey(a.summary, a.ticket_key)}
                </span>
                <span className="faint" style={{ fontSize: 12, whiteSpace: "nowrap" }}>
                  {timeAgo(a.ts)}
                </span>
              </li>
            ))}
          </ul>
        </section>
      </div>
    </div>
  );
}

function NextActionCard({ o, projectId }: { o: ReturnType<typeof useProjectOverview>["data"]; projectId: string }) {
  const go = useNav((s) => s.go);
  const openNew = () => useUi.getState().openNewTicket({ projectId });
  const t = o?.next_action;
  if (!o) return null;
  if (!t) {
    return (
      <section className="card card-pad next-action" aria-label="Next action">
        <span className="chip chip-accent" style={{ alignSelf: "flex-start" }}>
          Next action
        </span>
        <p className="muted" style={{ fontSize: 13 }}>
          No open tasks that can start now.{" "}
          <button type="button" className="link-btn" onClick={openNew}>
            Add one
          </button>
        </p>
      </section>
    );
  }
  const due = t.due_date ? dueLabel(t.due_date) : null;
  const facts = [
    t.estimate_minutes ? `Estimate ${formatMinutes(t.estimate_minutes)}` : null,
    due ? due.text : null,
  ].filter(Boolean);
  return (
    <section className="card card-pad next-action" aria-label="Next action">
      <span className="chip chip-accent" style={{ alignSelf: "flex-start" }}>
        Next action
      </span>
      <div className="next-action-body">
        <div style={{ flex: "1 1 280px", minWidth: 0 }}>
          <div className="key">{t.key}</div>
          <h2 className="next-action-title">{t.title}</h2>
          <div className="muted" style={{ fontSize: 13, display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <span className={statusChip(t.status)}>{STATUS_LABEL[t.status]}</span>
            {facts.join(" · ")}
          </div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn btn-primary btn-sm" onClick={() => go({ name: "ticket", id: t.id })}>
            Open task
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() =>
              void api
                .planAdd(t.id)
                .then(() => {
                  invalidateData();
                  useToasts.getState().push("info", `${t.key} added to Today`);
                })
                .catch(toastError)
            }
          >
            Add to Today
          </button>
        </div>
      </div>
    </section>
  );
}

function NextReleaseCard({ r, projectId }: { r: ReleaseWithStats; projectId: string }) {
  const go = useNav((s) => s.go);
  const due = r.release.due_date ? dueLabel(r.release.due_date) : null;
  return (
    <section className="card card-pad" aria-label="Next release">
      <div className="release-row-head">
        <span className="section-label">Next release</span>
        <button type="button" className="link-btn" onClick={() => go({ name: "project", id: projectId, view: "releases" })}>
          All releases
        </button>
      </div>
      <div className="release-row-head" style={{ marginTop: 6 }}>
        <h2 className="next-action-title" style={{ margin: 0 }}>
          {r.release.name}
        </h2>
        <span className={RELEASE_CHIP[r.release.status]}>{RELEASE_LABEL[r.release.status]}</span>
        <span style={{ flex: 1 }} />
        {due && <span className={due.cls}>{due.text}</span>}
      </div>
      <ReleaseProgress r={r} />
    </section>
  );
}
