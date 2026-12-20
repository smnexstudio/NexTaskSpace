// A project's Epics page, one epic, and the epic dialog.
import { useState } from "react";
import { api } from "../../api";
import type { EpicStatus } from "../../bindings/EpicStatus";
import type { EpicWithStats } from "../../bindings/EpicWithStats";
import type { TicketStatus } from "../../bindings/TicketStatus";
import { Modal, confirmDialog } from "../../components/Dialog";
import { ColorSwatches } from "../../components/ColorSwatches";
import { EmptyState } from "../../components/EmptyState";
import { Icon } from "../../components/Icon";
import { ProjectHeader } from "../../components/ProjectHeader";
import { OPEN_STATUSES, PROJECT_COLORS, STATUS_COLOR, STATUS_LABEL, formatMinutes } from "../../lib/format";
import { useNav } from "../../store/nav";
import { useUi } from "../../store/ui";
import { invalidateData, useEpicStats, useTickets } from "../../store/queries";
import { toastError } from "../../store/toast";
import { Missing, pct, useProject } from "./shared";

// ---- Epics ----

function epicState(e: EpicWithStats): { text: string; cls: string } {
  if (e.epic.status === "done") return { text: "Done", cls: "chip chip-ok" };
  if (e.total === 0 || e.done === 0) return { text: "Not started", cls: "chip" };
  if (e.blocked > 0) return { text: "At risk", cls: "chip chip-warn" };
  return { text: "On track", cls: "chip chip-ok" };
}

export function EpicsScreen({ id }: { id: string }) {
  const { p, missing } = useProject(id);
  const epics = useEpicStats(id).data ?? [];
  const [show, setShow] = useState<EpicStatus>("active");
  const [editing, setEditing] = useState<EpicWithStats | "new" | null>(null);
  const go = useNav((s) => s.go);
  if (missing) return <Missing />;
  if (!p) return null;
  const shown = epics.filter((e) => e.epic.status === show);
  const n = (s: EpicStatus) => epics.filter((e) => e.epic.status === s).length;

  return (
    <div className="page">
      <ProjectHeader p={p} view="epics" />
      <div className="epics-bar">
        <div className="seg" role="group" aria-label="Epic status">
          {(["active", "done"] as EpicStatus[]).map((s) => (
            <button key={s} type="button" className={show === s ? "on" : ""} aria-pressed={show === s} onClick={() => setShow(s)}>
              {s === "active" ? "Active" : "Done"} {n(s)}
            </button>
          ))}
        </div>
        {p.project.status !== "archived" && (
          <button type="button" className="btn btn-primary btn-sm" onClick={() => setEditing("new")}>
            <Icon name="plus" small />
            New epic
          </button>
        )}
      </div>
      {shown.length === 0 ? (
        <section className="card">
          <EmptyState icon="bolt" title={show === "active" ? "No active epics" : "No finished epics"}>
            {show === "active"
              ? "An epic groups the tasks of one larger piece of work, so you can see how far along it is."
              : "Mark an epic done when its work is finished. It moves here."}
          </EmptyState>
        </section>
      ) : (
        <div className="epic-grid">
          {shown.map((e) => {
            const st = epicState(e);
            return (
              <article key={e.epic.id} className="card card-pad epic-card" aria-label={e.epic.title}>
                <div className="epic-card-head">
                  <span className="dot" style={{ background: e.epic.color }} aria-hidden="true" />
                  <h2 className="epic-card-title">
                    <button
                      type="button"
                      className="link-btn epic-card-link"
                      onClick={() => go({ name: "project", id, view: "epics", epicId: e.epic.id })}
                    >
                      {e.epic.title}
                    </button>
                  </h2>
                  <span className={st.cls}>{st.text}</span>
                </div>
                {e.epic.description && <p className="muted" style={{ fontSize: 13 }}>{e.epic.description}</p>}
                <div>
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
                  <div className="muted epic-card-meta">
                    <span>
                      {e.done} of {e.total} tasks done
                    </span>
                    <span>{e.minutes_left > 0 ? `${formatMinutes(e.minutes_left)} left` : "Nothing estimated left"}</span>
                  </div>
                </div>
                <div className="epic-card-foot">
                  <span className="chip">{e.blocked > 0 ? `${e.blocked} blocked` : "None blocked"}</span>
                  <span style={{ flex: 1 }} />
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => go({ name: "project", id, view: "epics", epicId: e.epic.id })}
                  >
                    Open
                  </button>
                  <button type="button" className="btn btn-sm btn-ghost" onClick={() => setEditing(e)}>
                    Edit
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      )}
      {editing && (
        <EpicDialog projectId={id} epic={editing === "new" ? null : editing} count={epics.length} onClose={() => setEditing(null)} />
      )}
    </div>
  );
}

/** Stages an epic's tasks are grouped by on its page, in order. */
const EPIC_GROUPS: TicketStatus[] = ["inbox", "backlog", "todo", "in_progress", "review", "done", "cancelled"];

/** One epic (Project › Epics › name): its progress and every task in it, done ones included. */
export function EpicScreen({ id, epicId }: { id: string; epicId: string }) {
  const { p, missing } = useProject(id);
  const stats = useEpicStats(id);
  const e = stats.data?.find((x) => x.epic.id === epicId);
  const go = useNav((s) => s.go);
  const open = useTickets({ project_ids: [id], epic_ids: [epicId] }).data ?? [];
  const archived = useTickets({ project_ids: [id], epic_ids: [epicId], archived: true }).data ?? [];
  const candidates = (useTickets({ project_ids: [id], statuses: [...OPEN_STATUSES] }).data ?? []).filter(
    (t) => t.epic_id !== epicId,
  );
  const [editing, setEditing] = useState(false);
  if (missing) return <Missing />;
  if (!p) return null;
  if (stats.isSuccess && !e) {
    return (
      <div className="page">
        <EmptyState icon="bolt" title="Epic not found">
          It may have been deleted.{" "}
          <button type="button" className="link-btn" onClick={() => go({ name: "project", id, view: "epics" })}>
            Go to Epics
          </button>
        </EmptyState>
      </div>
    );
  }
  if (!e) return null;
  const epic = e.epic;
  const readOnly = p.project.status === "archived";
  const tasks = [...open, ...archived];
  const st = epicState(e);

  const setEpic = async (ticketId: string, epicIdOrNull: string | null) => {
    try {
      await api.updateTicket(ticketId, { epic_id: epicIdOrNull });
      invalidateData();
    } catch (err) {
      toastError(err);
    }
  };
  const setStatus = async (status: EpicStatus) => {
    try {
      await api.updateEpic(epic.id, { status });
      invalidateData();
    } catch (err) {
      toastError(err);
    }
  };
  const remove = async () => {
    const ok = await confirmDialog({
      title: `Delete ${epic.title}?`,
      body: "Its tasks stay in the project, without an epic.",
      confirmLabel: "Delete epic",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteEpic(epic.id);
      invalidateData();
      go({ name: "project", id, view: "epics" });
    } catch (err) {
      toastError(err);
    }
  };

  return (
    <div className="page">
      <div className="page-head">
        <div className="epic-head">
          <span className="dot epic-head-dot" style={{ background: epic.color }} aria-hidden="true" />
          <div style={{ minWidth: 0 }}>
            <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
              <h1 className="page-title">{epic.title}</h1>
              <span className={st.cls}>{st.text}</span>
            </div>
            {epic.description && <p className="page-sub muted">{epic.description}</p>}
          </div>
        </div>
        {!readOnly && (
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <button type="button" className="btn btn-sm" onClick={() => setEditing(true)}>
              Edit
            </button>
            <button type="button" className="btn btn-sm" onClick={() => void setStatus(epic.status === "done" ? "active" : "done")}>
              {epic.status === "done" ? "Reopen epic" : "Mark done"}
            </button>
            <button type="button" className="btn btn-sm btn-ghost" onClick={() => void remove()}>
              Delete
            </button>
          </div>
        )}
      </div>
      <section className="card card-pad">
        <div
          className="bar"
          role="progressbar"
          aria-label={`${epic.title} progress`}
          aria-valuenow={Math.round((e.done / Math.max(1, e.total)) * 100)}
          aria-valuemin={0}
          aria-valuemax={100}
        >
          <span style={{ width: pct(e.done, e.total), background: epic.color }} />
        </div>
        <div className="muted epic-card-meta">
          <span>
            {e.done} of {e.total} tasks done
            {e.blocked > 0 ? `, ${e.blocked} blocked` : ""}
          </span>
          <span>{e.minutes_left > 0 ? `${formatMinutes(e.minutes_left)} left` : "Nothing estimated left"}</span>
        </div>
      </section>
      {!readOnly && (
        <div className="epics-bar">
          {candidates.length > 0 ? (
            <select
              className="filter-select"
              aria-label="Add a task to this epic"
              value=""
              onChange={(ev) => ev.target.value && void setEpic(ev.target.value, epic.id)}
            >
              <option value="">Add a task…</option>
              {candidates.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.key} {t.title}
                </option>
              ))}
            </select>
          ) : (
            <span />
          )}
          <button
            type="button"
            className="btn btn-primary btn-sm"
            onClick={() => useUi.getState().openNewTicket({ projectId: id, epicId: epic.id })}
          >
            <Icon name="plus" small />
            New task
          </button>
        </div>
      )}
      {tasks.length === 0 ? (
        <section className="card">
          <EmptyState icon="bolt" title="No tasks in this epic">
            Add an existing task, or create a new one here.
          </EmptyState>
        </section>
      ) : (
        EPIC_GROUPS.map((s) => {
          const group = tasks.filter((t) => t.status === s);
          if (group.length === 0) return null;
          return (
            <section key={s} className="card epic-group" aria-labelledby={`eg-${s}`}>
              <h2 id={`eg-${s}`} className="epic-group-title">
                <span className="dot" style={{ background: STATUS_COLOR[s] }} aria-hidden="true" />
                {s === "done" ? "Done" : STATUS_LABEL[s]}
                <span className="muted" style={{ fontWeight: 400 }}>
                  {group.length}
                </span>
              </h2>
              <ul className="release-tasks epic-tasks">
                {group.map((t) => (
                  <li key={t.id}>
                    <span className="key">{t.key}</span>
                    <button type="button" className="link-btn release-task-title" onClick={() => go({ name: "ticket", id: t.id })}>
                      {t.title}
                    </button>
                    {t.blocked && <span className="chip chip-bad chip-xs">Blocked</span>}
                    {t.archived_at && <span className="chip chip-xs">In History</span>}
                    <span className="mono muted" style={{ fontSize: 12 }}>
                      {formatMinutes(t.estimate_minutes)}
                    </span>
                    {!readOnly && (
                      <button
                        type="button"
                        className="icon-btn"
                        aria-label={`Remove ${t.key} from ${epic.title}`}
                        onClick={() => void setEpic(t.id, null)}
                      >
                        <Icon name="close" small />
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            </section>
          );
        })
      )}
      {editing && <EpicDialog projectId={id} epic={e} count={0} onClose={() => setEditing(false)} />}
    </div>
  );
}

function EpicDialog({
  projectId,
  epic,
  count,
  onClose,
}: {
  projectId: string;
  epic: EpicWithStats | null;
  count: number;
  onClose: () => void;
}) {
  const [title, setTitle] = useState(epic?.epic.title ?? "");
  const [description, setDescription] = useState(epic?.epic.description ?? "");
  const [color, setColor] = useState(epic?.epic.color ?? PROJECT_COLORS[count % PROJECT_COLORS.length]);
  const [busy, setBusy] = useState(false);

  async function save(status?: EpicStatus) {
    setBusy(true);
    try {
      if (epic) {
        await api.updateEpic(epic.epic.id, { title, description, color, ...(status ? { status } : {}) });
      } else {
        const made = await api.createEpic(projectId, title.trim(), color);
        if (description.trim()) await api.updateEpic(made.id, { description });
      }
      invalidateData();
      onClose();
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  }

  const name = epic ? "Edit epic" : "New epic";
  return (
    <Modal title={name} onClose={onClose} width={480}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div className="modal-body">
          <h2 className="modal-title">{name}</h2>
          <div className="field">
            <label className="field-label" htmlFor="ep-title">
              Name
            </label>
            <input
              id="ep-title"
              className="input"
              value={title}
              maxLength={80}
              required
              data-autofocus
              onChange={(e) => setTitle(e.target.value)}
            />
          </div>
          <div className="field">
            <label className="field-label" htmlFor="ep-desc">
              Description
            </label>
            <textarea
              id="ep-desc"
              className="input"
              rows={3}
              maxLength={300}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
            />
          </div>
          <fieldset className="field" style={{ border: 0, padding: 0, margin: 0 }}>
            <legend className="field-label" style={{ marginBottom: 6 }}>
              Colour
            </legend>
            <ColorSwatches
              name="ep-color"
              colors={PROJECT_COLORS}
              value={color}
              onChange={setColor}
              preview={(c) => (
                <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 8 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 600 }}>
                    <span style={{ width: 10, height: 10, borderRadius: 3, background: c }} />
                    {title.trim() || "Epic title"}
                  </div>
                  <div style={{ height: 6, borderRadius: 9, background: "var(--line)" }}>
                    <div style={{ width: "40%", height: 6, borderRadius: 9, background: c }} />
                  </div>
                </div>
              )}
            />
          </fieldset>
        </div>
        <div className="modal-foot">
          {epic && (
            <button
              type="button"
              className="btn btn-sm"
              disabled={busy}
              onClick={() => void save(epic.epic.status === "done" ? "active" : "done")}
            >
              {epic.epic.status === "done" ? "Reopen epic" : "Mark epic done"}
            </button>
          )}
          <span style={{ flex: 1 }} />
          <button type="button" className="btn btn-sm" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-sm btn-primary" disabled={busy || !title.trim()}>
            {epic ? "Save" : "Create epic"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
