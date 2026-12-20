// Minimal create-ticket dialog (plan D13): title, project, type, priority,
// status, estimate and due date.
import { useEffect, useState } from "react";
import { api, ApiError } from "../api";
import type { Priority } from "../bindings/Priority";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketType } from "../bindings/TicketType";
import {
  ALL_STATUSES,
  PRIORITIES,
  PRIORITY_LABEL,
  STATUS_LABEL,
  TYPES,
  TYPE_LABEL,
  parseMinutes,
} from "../lib/format";
import { notifyCreated, orderForPicker, pickActiveProject, rememberProject } from "../lib/created";
import { useNav } from "../store/nav";
import { invalidateData, useProjects } from "../store/queries";
import { toastError } from "../store/toast";
import { useUi, type NewTicketDefaults } from "../store/ui";
import { confirmDialog, Modal } from "./Dialog";

export function NewTicketDialog() {
  const defaults = useUi((s) => s.newTicket);
  const close = useUi((s) => s.closeNewTicket);
  if (!defaults) return null;
  return <NewTicketForm defaults={defaults} onClose={close} />;
}

function NewTicketForm({ defaults, onClose }: { defaults: NewTicketDefaults; onClose: () => void }) {
  const projects = (useProjects().data ?? []).filter((p) => p.project.status !== "archived");
  const route = useNav((s) => s.route);
  const go = useNav((s) => s.go);
  const contextProject = route.name === "project" ? route.id : undefined;
  const wanted = defaults.projectId ?? contextProject;
  // Never start in a paused project: preselect an active one and say why.
  const [projectId, setProjectId] = useState(() => pickActiveProject(projects, wanted));
  // The project list may arrive after the dialog opens: choose then.
  const loaded = projects.length > 0;
  useEffect(() => {
    if (loaded && !projectId) setProjectId(pickActiveProject(projects, wanted));
  }, [loaded, projectId, projects, wanted]);
  const skipped = projects.find((p) => p.project.id === wanted && p.project.status === "paused")?.project;
  const chosen = projects.find((p) => p.project.id === projectId)?.project;
  const { active, paused } = orderForPicker(projects);
  const [title, setTitle] = useState(defaults.title ?? "");
  const [type, setType] = useState<TicketType>(defaults.type ?? "task");
  const [priority, setPriority] = useState<Priority>(defaults.priority ?? "medium");
  const [status, setStatus] = useState<TicketStatus>(defaults.status ?? "backlog");
  const [estimate, setEstimate] = useState("");
  const [due, setDue] = useState("");
  const [busy, setBusy] = useState(false);
  // An empty title is explained under the field once Create is pressed,
  // instead of a dimmed button with no reason.
  const [tried, setTried] = useState(false);
  const minutes = parseMinutes(estimate);
  const noTitle = !title.trim();

  if (projects.length === 0) {
    return (
      <Modal title="New task" onClose={onClose} width={420}>
        <div className="modal-body">
          <h2 className="modal-title">Create a project first</h2>
          <p className="muted" style={{ fontSize: 13 }}>
            Every task belongs to a project. Create one, then add tasks to it.
          </p>
        </div>
        <div className="modal-foot">
          <button type="button" className="btn btn-sm" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-sm btn-primary"
            data-autofocus
            onClick={() => {
              onClose();
              useUi.getState().openProjectDialog("new");
            }}
          >
            New project
          </button>
        </div>
      </Modal>
    );
  }

  async function submit(e: React.FormEvent, open: boolean) {
    e.preventDefault();
    if (noTitle) {
      setTried(true);
      document.getElementById("nt-title")?.focus();
      return;
    }
    if (minutes === undefined) return;
    setBusy(true);
    const input = {
      project_id: projectId,
      title,
      type,
      priority,
      status,
      estimate_minutes: minutes ?? undefined,
      due_date: due || undefined,
      epic_id: defaults.epicId && projectId === defaults.projectId ? defaults.epicId : undefined,
      // The board column only holds while the task stays where its + was pressed.
      board_column_id:
        defaults.boardColumnId && projectId === defaults.projectId && status === defaults.status
          ? defaults.boardColumnId
          : undefined,
    };
    try {
      let t;
      try {
        t = await api.createTicket(input);
      } catch (err) {
        if (err instanceof ApiError && err.code === "wip_limit") {
          // Creating straight into In progress counts against the WIP limit.
          const ok = await confirmDialog({
            title: "Over the WIP limit",
            body: `${err.message} Create it in Ready instead?`,
            confirmLabel: "Create in Ready",
          });
          if (!ok) return;
          t = await api.createTicket({ ...input, status: "todo", board_column_id: undefined });
        } else {
          throw err;
        }
      }
      // Created from a release's page: put it in that release.
      if (defaults.releaseId && projectId === defaults.projectId) {
        await api.updateTicket(t.id, { release_id: defaults.releaseId });
      }
      invalidateData();
      rememberProject(projectId);
      notifyCreated(t);
      onClose();
      if (open) go({ name: "ticket", id: t.id });
    } catch (err) {
      toastError(err);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title="New task" onClose={onClose} width={560}>
      <form onSubmit={(e) => submit(e, false)}>
        <div className="modal-body">
          <h2 className="modal-title">New task</h2>
          {chosen?.status === "paused" ? (
            <div className="callout callout-warn" role="status">
              <strong>{chosen.name} is paused.</strong> This task won't appear on Today or the all-projects board
              until you resume the project.
              <div className="callout-actions">
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => {
                    setStatus("inbox");
                    setProjectId(pickActiveProject(projects));
                  }}
                >
                  Add to Inbox instead
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() =>
                    void api
                      .setProjectStatus(chosen.id, "active")
                      .then(() => invalidateData())
                      .catch(toastError)
                  }
                >
                  Resume {chosen.name}
                </button>
              </div>
            </div>
          ) : (
            skipped &&
            chosen && (
              <p className="note" role="status">
                {skipped.name} is paused, so {chosen.name} is selected. Change it any time.
              </p>
            )
          )}
          <div className="field">
            <label className="field-label" htmlFor="nt-title">
              Title
            </label>
            <input
              id="nt-title"
              className="input"
              value={title}
              maxLength={200}
              aria-invalid={tried && noTitle}
              aria-describedby={tried && noTitle ? "nt-title-err" : undefined}
              data-autofocus
              onChange={(e) => setTitle(e.target.value)}
            />
            {tried && noTitle && (
              <p id="nt-title-err" className="field-error">
                Add a title to create the task.
              </p>
            )}
          </div>
          <div className="field">
            <label className="field-label" htmlFor="nt-project">
              Project
            </label>
            <select id="nt-project" className="input" value={projectId} onChange={(e) => setProjectId(e.target.value)}>
              {active.map((p) => (
                <option key={p.project.id} value={p.project.id}>
                  {p.project.name} ({p.project.key})
                </option>
              ))}
              {paused.length > 0 && (
                <optgroup label="Paused">
                  {paused.map((p) => (
                    <option key={p.project.id} value={p.project.id}>
                      {p.project.name} ({p.project.key}, paused)
                    </option>
                  ))}
                </optgroup>
              )}
            </select>
          </div>
          <div className="form-grid">
            <div className="field">
              <label className="field-label" htmlFor="nt-status">
                Status
              </label>
              <select
                id="nt-status"
                className="input"
                value={status}
                onChange={(e) => setStatus(e.target.value as TicketStatus)}
              >
                {ALL_STATUSES.map((s) => (
                  <option key={s} value={s}>
                    {STATUS_LABEL[s]}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="nt-type">
                Type
              </label>
              <select id="nt-type" className="input" value={type} onChange={(e) => setType(e.target.value as TicketType)}>
                {TYPES.map((t) => (
                  <option key={t} value={t}>
                    {TYPE_LABEL[t]}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="nt-priority">
                Priority
              </label>
              <select
                id="nt-priority"
                className="input"
                value={priority}
                onChange={(e) => setPriority(e.target.value as Priority)}
              >
                {PRIORITIES.map((p) => (
                  <option key={p} value={p}>
                    {PRIORITY_LABEL[p]}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label className="field-label" htmlFor="nt-estimate">
                Estimate
              </label>
              <input
                id="nt-estimate"
                className="input mono"
                placeholder="2h 30m"
                value={estimate}
                aria-invalid={minutes === undefined}
                aria-describedby={minutes === undefined ? "nt-estimate-err" : undefined}
                onChange={(e) => setEstimate(e.target.value)}
              />
              {minutes === undefined && (
                <p id="nt-estimate-err" className="field-error">
                  Try 2h, 45m or 1h 30m
                </p>
              )}
            </div>
            <div className="field">
              <label className="field-label" htmlFor="nt-due">
                Due date
              </label>
              <input id="nt-due" type="date" className="input" value={due} onChange={(e) => setDue(e.target.value)} />
            </div>
          </div>
        </div>
        <div className="modal-foot">
          <button type="button" className="btn btn-sm" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-sm"
            disabled={busy || !projectId || minutes === undefined}
            onClick={(e) => submit(e, true)}
          >
            Create and open
          </button>
          <button type="submit" className="btn btn-sm btn-primary" disabled={busy || !projectId || minutes === undefined}>
            {chosen?.status === "paused" ? `Create in ${chosen.name}` : "Create"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
