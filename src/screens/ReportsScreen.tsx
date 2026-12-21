// Reports: how much got done, whether the backlog is growing, how often the
// day's plan was finished, where the time went and what has waited longest.
// For all projects or one, over 4 weeks, 12 weeks or a year.
import { useMemo, useState } from "react";
import type { ReportShare } from "../bindings/ReportShare";
import type { ReportView } from "../bindings/ReportView";
import { BarChart, LineChart, ShareBar, Sparkline, type Share } from "../components/charts";
import { EmptyState } from "../components/EmptyState";
import { ProjectHeader } from "../components/ProjectHeader";
import { addDays, dayLong, mondayOf, parseIso, weekdayNames } from "../lib/dates";
import { STATUS_LABEL, TYPE_LABEL, formatMinutes, isoDate } from "../lib/format";
import { useNarrow } from "../lib/layout";
import { useNav } from "../store/nav";
import { useProjects, useReport } from "../store/queries";

const RANGES = [
  { weeks: 4, label: "4 weeks" },
  { weeks: 12, label: "12 weeks" },
  { weeks: 52, label: "Year" },
] as const;
const RANGE_KEY = "nts.reportWeeks";
type Group = "project" | "type" | "epic";
const GROUPS: { id: Group; label: string }[] = [
  { id: "project", label: "Project" },
  { id: "type", label: "Type" },
  { id: "epic", label: "Epic" },
];
/** Fixed colours for task types (validated categorical slots). */
const TYPE_COLOR: Record<string, string> = {
  task: "var(--viz-1)",
  feature: "var(--viz-2)",
  bug: "var(--viz-3)",
  chore: "var(--viz-4)",
};

function storedWeeks(): number {
  try {
    const n = Number(localStorage.getItem(RANGE_KEY));
    return RANGES.some((r) => r.weeks === n) ? n : 12;
  } catch {
    return 12;
  }
}

const sum = (xs: number[]) => xs.reduce((a, b) => a + b, 0);
const pct = (a: number, b: number) => (b > 0 ? Math.round((a / b) * 100) : null);

/** "7 Dec". */
function shortDate(date: string): string {
  return parseIso(date).toLocaleDateString(undefined, { day: "numeric", month: "short" });
}

function daysSince(ms: number, now = Date.now()): number {
  return Math.floor((now - ms) / 86_400_000);
}

function Tile({ label, value, note, trend, trendLabel }: { label: string; value: string; note: string; trend: number[]; trendLabel: string }) {
  return (
    <div className="card card-pad rep-tile">
      <span className="stat-label">{label}</span>
      <div className="rep-tile-row">
        <span className="rep-tile-value">{value}</span>
        <Sparkline values={trend} label={trendLabel} />
      </div>
      <span className="muted rep-tile-note">{note}</span>
    </div>
  );
}

function PlanGrid({ v }: { v: ReportView }) {
  const today = v.today;
  const first = mondayOf(addDays(today, -27));
  const end = addDays(mondayOf(today), 6);
  const plans = new Map(v.plan_days.map((d) => [d.date, d]));
  const days: string[] = [];
  for (let d = first; d <= end; d = addDays(d, 1)) days.push(d);
  return (
    <div className="rep-plan" role="group" aria-label="Plan hit rate by day">
      {weekdayNames().map((n) => (
        <span key={n} className="rep-plan-dow" aria-hidden="true">
          {n}
        </span>
      ))}
      {days.map((d) => {
        const p = plans.get(d);
        const date = parseIso(d).getDate();
        if (d > today) return <span key={d} className="rep-plan-day future" aria-hidden="true" />;
        if (!p || p.planned === 0) {
          return (
            <span key={d} className="rep-plan-day none" title={`${dayLong(d)}: no plan`}>
              <span className="rep-plan-date">{date}</span>
              <span aria-hidden="true">–</span>
              <span className="sr-only">{`${dayLong(d)}: no plan`}</span>
            </span>
          );
        }
        const r = p.done / p.planned;
        const q = r >= 1 ? 4 : r >= 0.75 ? 3 : r >= 0.5 ? 2 : 1;
        const text = `${dayLong(d)}: ${p.done} of ${p.planned} planned tasks done`;
        return (
          <span key={d} className={`rep-plan-day q${q}`} title={text}>
            <span className="rep-plan-date">{date}</span>
            <span className="rep-plan-ratio" aria-hidden="true">
              {p.done}/{p.planned}
            </span>
            <span className="sr-only">{text}</span>
          </span>
        );
      })}
    </div>
  );
}

function sharesOf(v: ReportView, group: Group): ReportShare[] {
  return group === "project" ? v.by_project : group === "type" ? v.by_type : v.by_epic;
}

function shareName(group: Group, s: ReportShare): string {
  if (group === "type") return TYPE_LABEL[s.id as keyof typeof TYPE_LABEL] ?? s.name;
  return s.name;
}

function shareColor(group: Group, s: ReportShare): string {
  if (group === "type") return TYPE_COLOR[s.id] ?? "var(--paused)";
  return s.color ?? "var(--paused)";
}

function WhereTimeGoes({ v, weeks }: { v: ReportView; weeks: number }) {
  const [group, setGroup] = useState<Group>("project");
  const list = sharesOf(v, group);
  const minutes = sum(list.map((s) => s.minutes));
  const tasks = sum(list.map((s) => s.tasks));
  const byTime = minutes > 0;
  const total = byTime ? minutes : tasks;
  const shares: Share[] = list.map((s) => ({
    key: s.id || "none",
    name: shareName(group, s),
    label: shareName(group, s),
    color: shareColor(group, s),
    value: byTime ? s.minutes : s.tasks,
  }));
  const summary = shares.map((s) => `${s.label} ${Math.round((s.value / Math.max(1, total)) * 100)}%`).join(", ");
  return (
    <section className="card card-pad rep-card" aria-labelledby="rep-where">
      <div className="rep-card-head">
        <h2 id="rep-where" className="rep-card-title">
          Where the time goes
        </h2>
        <div className="seg seg-sm" role="group" aria-label="Group by">
          {GROUPS.map((g) => (
            <button key={g.id} type="button" className={group === g.id ? "on" : ""} aria-pressed={group === g.id} onClick={() => setGroup(g.id)}>
              {g.label}
            </button>
          ))}
        </div>
      </div>
      {tasks === 0 ? (
        <p className="muted rep-sub">Nothing done in these {weeks} weeks yet.</p>
      ) : (
        <>
          <p className="muted rep-sub">
            {byTime
              ? `Estimated time of done tasks, ${weeks} weeks: ${formatMinutes(minutes)}`
              : `${tasks} done tasks, ${weeks} weeks. None had an estimate, so this counts tasks.`}
          </p>
          <ShareBar shares={shares} summary={summary} />
          <table className="rep-table">
            <thead>
              <tr>
                <th scope="col" style={{ width: "46%" }}>
                  {GROUPS.find((g) => g.id === group)?.label}
                </th>
                <th scope="col" className="num" style={{ width: "18%" }}>
                  Tasks
                </th>
                <th scope="col" className="num" style={{ width: "18%" }}>
                  Time
                </th>
                <th scope="col" className="num" style={{ width: "18%" }}>
                  Share
                </th>
              </tr>
            </thead>
            <tbody>
              {list.map((s, i) => (
                <tr key={s.id || "none"}>
                  <th scope="row">
                    <span className="rep-swatch-row">
                      <span className="rep-swatch" style={{ background: shares[i].color }} aria-hidden="true" />
                      {shareName(group, s)}
                    </span>
                  </th>
                  <td className="num">{s.tasks}</td>
                  <td className="num">{s.minutes ? formatMinutes(s.minutes) : "–"}</td>
                  <td className="num">{Math.round(((byTime ? s.minutes : s.tasks) / Math.max(1, total)) * 100)}%</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}

function Oldest({ v }: { v: ReportView }) {
  const go = useNav((s) => s.go);
  const narrow = useNarrow();
  const now = Date.now();
  return (
    <section className="card card-pad rep-card" aria-labelledby="rep-old">
      <div className="rep-card-head">
        <h2 id="rep-old" className="rep-card-title">
          Oldest open tasks
        </h2>
        <span className="muted rep-sub">
          {v.old_count === 0
            ? "No open task is older than 90 days."
            : `${v.old_count} open ${v.old_count === 1 ? "task is" : "tasks are"} older than 90 days${v.old_parked ? `, ${v.old_parked} of them parked` : ""}`}
        </span>
      </div>
      {v.oldest.length === 0 ? (
        <p className="muted rep-sub">No open tasks.</p>
      ) : narrow ? (
        <ul className="rep-old-list">
          {v.oldest.map((t) => (
            <li key={t.id}>
              <button type="button" className="rep-old-open" onClick={() => go({ name: "ticket", id: t.id })}>
                <span>{t.title}</span>
                <span className="mono faint rep-old-meta">
                  {t.key} · {t.project_name} · {t.parked ? "Parked" : STATUS_LABEL[t.status]}
                </span>
              </button>
              <span className={daysSince(t.created_at, now) > 150 ? "rep-age old" : "rep-age"}>{daysSince(t.created_at, now)} days</span>
            </li>
          ))}
        </ul>
      ) : (
        <table className="rep-table">
          <thead>
            <tr>
              <th scope="col" style={{ width: "11%" }}>
                Key
              </th>
              <th scope="col" style={{ width: "43%" }}>
                Title
              </th>
              <th scope="col" style={{ width: "16%" }}>
                Project
              </th>
              <th scope="col" style={{ width: "14%" }}>
                Status
              </th>
              <th scope="col" className="num" style={{ width: "16%" }}>
                Open for
              </th>
            </tr>
          </thead>
          <tbody>
            {v.oldest.map((t) => {
              const days = daysSince(t.created_at, now);
              return (
                <tr key={t.id}>
                  <td className="mono faint">{t.key}</td>
                  <td>
                    <button type="button" className="link-btn rep-link" onClick={() => go({ name: "ticket", id: t.id })}>
                      {t.title}
                    </button>
                  </td>
                  <td>{t.project_name}</td>
                  <td>{t.parked ? "Parked" : STATUS_LABEL[t.status]}</td>
                  <td className={days > 150 ? "num rep-age old" : "num rep-age"}>{days} days</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </section>
  );
}

export function ReportsScreen({ projectId }: { projectId?: string }) {
  const go = useNav((s) => s.go);
  const projects = useProjects();
  const [weeks, setWeeksState] = useState(storedWeeks);
  const [filterProject, setFilterProject] = useState("");
  const pid = projectId ?? (filterProject || null);
  const report = useReport(weeks, pid);
  const v = report.data;
  const p = projectId ? projects.data?.find((x) => x.project.id === projectId) : undefined;

  const setWeeks = (n: number) => {
    try {
      localStorage.setItem(RANGE_KEY, String(n));
    } catch {
      // Remembered for this session only.
    }
    setWeeksState(n);
  };

  const facts = useMemo(() => {
    if (!v) return null;
    const w = v.weeks;
    const labels = w.map((x) => shortDate(x.start));
    const done = w.map((x) => x.done);
    const created = w.map((x) => x.created);
    const withDue = sum(w.map((x) => x.done_with_due));
    const onTime = sum(w.map((x) => x.done_on_time));
    const planned = sum(v.plan_days.map((d) => d.planned));
    const plannedDone = sum(v.plan_days.map((d) => d.done));
    const recent = w.slice(-8);
    return {
      labels,
      done,
      created,
      doneTotal: sum(done),
      createdTotal: sum(created),
      withDue,
      onTime,
      planned,
      plannedDone,
      thisWeek: done[done.length - 1] ?? 0,
      lastWeek: done[done.length - 2] ?? 0,
      planTrend: recent.map((x) => pct(x.planned_done, x.planned) ?? 0),
      onTimeTrend: recent.map((x) => pct(x.done_on_time, x.done_with_due) ?? 0),
      openTrend: recent.map((x) => x.open_at_end),
    };
  }, [v]);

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

  const diff = facts ? facts.thisWeek - facts.lastWeek : 0;
  const planPct = facts ? pct(facts.plannedDone, facts.planned) : null;
  const onTimePct = facts ? pct(facts.onTime, facts.withDue) : null;
  const backlog = facts ? facts.createdTotal - facts.doneTotal : 0;
  const range = RANGES.find((r) => r.weeks === weeks)?.label ?? `${weeks} weeks`;

  return (
    <div className="page rep-page">
      {p ? (
        <ProjectHeader p={p} view="reports" />
      ) : (
        <div className="page-head">
          <h1 className="page-title">Reports</h1>
        </div>
      )}
      <div className="rep-toolbar">
        <div className="seg" role="group" aria-label="Time range">
          {RANGES.map((r) => (
            <button key={r.weeks} type="button" className={weeks === r.weeks ? "on" : ""} aria-pressed={weeks === r.weeks} onClick={() => setWeeks(r.weeks)}>
              {r.label}
            </button>
          ))}
        </div>
        {!projectId && (
          <label className="cal-filter">
            <span className="muted">Project</span>
            <select className="input input-sm" value={filterProject} onChange={(e) => setFilterProject(e.target.value)}>
              <option value="">All projects</option>
              {(projects.data ?? []).map((x) => (
                <option key={x.project.id} value={x.project.id}>
                  {x.project.name}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>

      {v && facts && (
        <>
          <div className="rep-tiles">
            <Tile
              label="Done this week"
              value={String(facts.thisWeek)}
              note={diff === 0 ? "Same as last week" : `${Math.abs(diff)} ${diff > 0 ? "more" : "fewer"} than last week`}
              trend={facts.done.slice(-8)}
              trendLabel="Done per week, last 8 weeks"
            />
            <Tile
              label="Plan hit rate"
              value={planPct === null ? "–" : `${planPct}%`}
              note={facts.planned ? `${facts.plannedDone} of ${facts.planned} planned, last 4 weeks` : "No plans in the last 4 weeks"}
              trend={facts.planTrend}
              trendLabel="Plan hit rate by week"
            />
            <Tile
              label="Done on time"
              value={onTimePct === null ? "–" : `${onTimePct}%`}
              note={facts.withDue ? `Of ${facts.withDue} done tasks with a due date` : "No done task had a due date"}
              trend={facts.onTimeTrend}
              trendLabel="On-time rate by week"
            />
            <Tile
              label="Open tasks"
              value={String(v.open_count)}
              note={`${v.parked_count} parked, ${v.inbox_count} in the Inbox`}
              trend={facts.openTrend}
              trendLabel="Open tasks at the end of each week"
            />
          </div>

          <div className="rep-pair">
            <section className="card card-pad rep-card" aria-labelledby="rep-done">
              <div className="rep-card-head">
                <h2 id="rep-done" className="rep-card-title">
                  Done per week
                </h2>
                <span className="muted rep-sub">
                  {facts.doneTotal} {facts.doneTotal === 1 ? "task" : "tasks"} in {range.toLowerCase() === "year" ? "a year" : range},{" "}
                  {Math.round(facts.doneTotal / weeks)} a week on average
                </span>
              </div>
              <BarChart
                labels={facts.labels}
                values={facts.done}
                summary={`Tasks done per week, ${range}. ${facts.doneTotal} in all.`}
                unit={(n) => `${n} done`}
              />
            </section>
            <section className="card card-pad rep-card" aria-labelledby="rep-flow">
              <div className="rep-card-head">
                <h2 id="rep-flow" className="rep-card-title">
                  Created vs done
                </h2>
                <span className="muted rep-sub">
                  {backlog === 0
                    ? "The backlog held steady"
                    : backlog > 0
                      ? `Backlog grew by ${backlog} ${backlog === 1 ? "task" : "tasks"}`
                      : `Backlog shrank by ${-backlog} ${backlog === -1 ? "task" : "tasks"}`}
                </span>
              </div>
              <div className="rep-legend" aria-hidden="true">
                <span>
                  <svg width="18" height="4">
                    <line className="chart-line s-done" x1="0" x2="18" y1="2" y2="2" />
                  </svg>
                  Done {facts.doneTotal}
                </span>
                <span>
                  <svg width="18" height="4">
                    <line className="chart-line s-new" x1="0" x2="18" y1="2" y2="2" strokeDasharray="4 3" />
                  </svg>
                  Created {facts.createdTotal}
                </span>
              </div>
              <LineChart
                labels={facts.labels}
                series={[
                  { name: "Done", values: facts.done, className: "s-done" },
                  { name: "Created", values: facts.created, className: "s-new", dashed: true },
                ]}
                summary={`Tasks created and done per week, ${range}: done ${facts.doneTotal}, created ${facts.createdTotal}.`}
              />
            </section>
          </div>

          <div className="rep-pair">
            <section className="card card-pad rep-card" aria-labelledby="rep-plan">
              <div className="rep-card-head">
                <h2 id="rep-plan" className="rep-card-title">
                  Plan hit rate
                </h2>
                {planPct !== null && (
                  <span className="muted rep-sub">
                    {planPct}%, {facts.plannedDone} of {facts.planned} planned tasks
                  </span>
                )}
              </div>
              <p className="muted rep-sub">Tasks in each day's Today plan that were done that day. Last 4 weeks.</p>
              <PlanGrid v={v} />
              <div className="rep-legend">
                <span>
                  <span className="rep-swatch q1" aria-hidden="true" />
                  Under 50%
                </span>
                <span>
                  <span className="rep-swatch q2" aria-hidden="true" />
                  50–74%
                </span>
                <span>
                  <span className="rep-swatch q3" aria-hidden="true" />
                  75–99%
                </span>
                <span>
                  <span className="rep-swatch q4" aria-hidden="true" />
                  All done
                </span>
                <span>
                  <span className="rep-swatch none" aria-hidden="true" />
                  No plan
                </span>
              </div>
            </section>
            <WhereTimeGoes v={v} weeks={weeks} />
          </div>

          <Oldest v={v} />
          <p className="faint rep-foot">
            Worked out from your tasks on this computer{isoDate() === v.today ? "" : ` on ${v.today}`}. Nothing is sent anywhere.
          </p>
        </>
      )}
    </div>
  );
}
