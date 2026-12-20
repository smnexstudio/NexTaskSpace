// History (GHistory): closed tasks by week. Each Monday the weekly close
// moves the past week's Done and Cancelled tasks here.
import { useState } from "react";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import type { TicketSummary } from "../bindings/TicketSummary";
import { confirmDialog } from "../components/Dialog";
import { EmptyState } from "../components/EmptyState";
import { STATUS_LABEL, isoDate, startOfWeek, statusChip } from "../lib/format";
import { useNav } from "../store/nav";
import { invalidateData, useHistory, useProjects, useTickets } from "../store/queries";
import { toastError, useToasts } from "../store/toast";

type Week = { monday: number; tickets: TicketSummary[] };

function byWeek(tickets: TicketSummary[]): Week[] {
  const weeks = new Map<number, TicketSummary[]>();
  for (const t of tickets) {
    const monday = startOfWeek(new Date(t.done_at ?? t.updated_at));
    weeks.set(monday, [...(weeks.get(monday) ?? []), t]);
  }
  return [...weeks.entries()].sort((a, b) => b[0] - a[0]).map(([monday, tickets]) => ({ monday, tickets }));
}

const dayMonth = (ms: number) => new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short" });

function weekTitle(monday: number): string {
  const sunday = monday + 6 * 86_400_000;
  const year = new Date(monday).getFullYear() !== new Date().getFullYear() ? `, ${new Date(monday).getFullYear()}` : "";
  return `${dayMonth(monday)} to ${dayMonth(sunday)}${year}`;
}

export function HistoryScreen() {
  const all = useHistory().data;
  const projects = useProjects().data ?? [];
  const [projectId, setProjectId] = useState("");
  const closedNow = (useTickets({ statuses: ["done", "cancelled"] }).data ?? []).length;
  const go = useNav((s) => s.go);
  const tickets = (all ?? []).filter((t) => !projectId || t.project_id === projectId);
  const weeks = byWeek(tickets);

  async function closeNow() {
    const ok = await confirmDialog({
      title: "Close this week now?",
      body: `${closedNow} done or cancelled ${closedNow === 1 ? "task leaves" : "tasks leave"} the boards and ${closedNow === 1 ? "moves" : "move"} here. You can reopen any of them.`,
      confirmLabel: "Close week",
    });
    if (!ok) return;
    try {
      const n = await api.closeWeekNow();
      invalidateData();
      useToasts.getState().push("info", `${n} ${n === 1 ? "task" : "tasks"} moved to History`);
    } catch (e) {
      toastError(e);
    }
  }

  async function exportWeek(w: Week) {
    const week = isoDate(new Date(w.monday));
    const path = await saveDialog({
      title: "Export week",
      defaultPath: `week-of-${week}.md`,
      filters: [{ name: "Markdown", extensions: ["md"] }],
    });
    if (!path) return;
    try {
      await api.exportHistoryWeek(week, path);
      useToasts.getState().push("info", "Week exported");
    } catch (e) {
      toastError(e);
    }
  }

  async function reopen(t: TicketSummary) {
    try {
      await api.reopenTicket(t.id);
      invalidateData();
      useToasts.getState().push("info", `${t.key} reopened in Backlog`, {
        actions: [{ label: "View", run: () => go({ name: "ticket", id: t.id }) }],
      });
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1 className="page-title">History</h1>
          <p className="muted" style={{ margin: "4px 0 0", fontSize: 13 }}>
            Each Monday, the past week&apos;s done and cancelled tasks move here from the boards.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <select
            className="filter-select"
            aria-label="Project"
            value={projectId}
            onChange={(e) => setProjectId(e.target.value)}
          >
            <option value="">All projects</option>
            {projects.map((p) => (
              <option key={p.project.id} value={p.project.id}>
                {p.project.name}
              </option>
            ))}
          </select>
          <button type="button" className="btn btn-sm" disabled={closedNow === 0} onClick={() => void closeNow()}>
            Close this week now
          </button>
        </div>
      </div>
      {all && weeks.length === 0 && (
        <section className="card">
          <EmptyState icon="history" title="Nothing in History yet">
            Done and cancelled tasks stay on the boards until the week ends, then move here.
          </EmptyState>
        </section>
      )}
      {weeks.map((w) => {
        const done = w.tickets.filter((t) => t.status === "done").length;
        const cancelled = w.tickets.length - done;
        const heading = `history-${w.monday}`;
        return (
          <section key={w.monday} className="card history-week" aria-labelledby={heading}>
            <div className="row" style={{ borderTop: 0 }}>
              <div>
                <h2 id={heading} className="card-title">
                  {weekTitle(w.monday)}
                </h2>
                <span className="muted" style={{ fontSize: 12 }}>
                  {done} done{cancelled > 0 ? `, ${cancelled} cancelled` : ""}
                </span>
              </div>
              <button type="button" className="btn btn-sm btn-ghost" onClick={() => void exportWeek(w)}>
                Export week
              </button>
            </div>
            <ul className="history-list">
              {w.tickets.map((t) => (
                <li key={t.id} className="history-row">
                  <span className="sqs" style={{ background: t.project_color }} aria-hidden="true" />
                  <span className="key">{t.key}</span>
                  <span className="history-title">
                    <button type="button" className="link-btn" onClick={() => go({ name: "ticket", id: t.id })}>
                      {t.title}
                    </button>
                    {t.status === "cancelled" && (
                      <span className="faint history-reason">{t.cancel_reason ?? "No reason given"}</span>
                    )}
                  </span>
                  <span className={statusChip(t.status)}>{STATUS_LABEL[t.status]}</span>
                  <span className="faint history-date">{t.done_at ? dayMonth(t.done_at) : ""}</span>
                  <button type="button" className="btn btn-sm btn-ghost" onClick={() => void reopen(t)}>
                    Reopen
                  </button>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}
