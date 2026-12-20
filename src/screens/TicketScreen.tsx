// Ticket detail (design GTicket): title, description, comments and activity
// in the main column; properties, attachments and agent access in the aside.
import { useEffect, useState } from "react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import type { Attachment } from "../bindings/Attachment";
import type { Priority } from "../bindings/Priority";
import type { TicketDetail } from "../bindings/TicketDetail";
import type { TicketPatch } from "../bindings/TicketPatch";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketType } from "../bindings/TicketType";
import { confirmDialog, promptDialog } from "../components/Dialog";
import { EmptyState } from "../components/EmptyState";
import { Icon } from "../components/Icon";
import { useCrumb } from "../components/TopBar";
import { LABEL_COLORS, LabelChip, LabelChips } from "../components/LabelChip";
import { UpdatedBadge } from "../components/UpdatedBadge";
import {
  PRIORITIES,
  PRIORITY_LABEL,
  PROJECT_COLORS,
  SETTABLE_STATUSES,
  STATUS_LABEL,
  TYPES,
  TYPE_LABEL,
  dueLabel,
  formatMinutes,
  isClosed,
  parseMinutes,
  typeChip,
} from "../lib/format";
import { blobUrl, formatBytes } from "../lib/blobs";
import { cancelTicket, editCancelReason, moveTicket } from "../lib/moves";
import { useNav } from "../store/nav";
import { useUi } from "../store/ui";
import { pageKeyBusy } from "../lib/keys";
import { matches } from "../lib/shortcuts";
import { useNarrow } from "../lib/layout";
import { invalidateData, useEpics, useLabels, useProjects, useReleases, useTicket } from "../store/queries";
import { toastError, useToasts } from "../store/toast";
import { TicketBody } from "./TicketBody";

export function TicketScreen({ id }: { id: string }) {
  const q = useTicket(id);
  const go = useNav((s) => s.go);

  useEffect(() => {
    if (q.data) useCrumb.setState({ projectId: q.data.ticket.project_id, label: q.data.ticket.key });
    return () => useCrumb.setState({ projectId: null, label: null });
  }, [q.data]);

  if (q.isError) {
    return (
      <div className="page">
        <EmptyState icon="backlog" title="Task not found">
          It may have been deleted.{" "}
          <button type="button" className="link-btn" onClick={() => go({ name: "today" })}>
            Go to Today
          </button>
        </EmptyState>
      </div>
    );
  }
  if (!q.data) return null;
  return <TicketView key={q.data.ticket.id} d={q.data} />;
}

async function patch(id: string, p: TicketPatch) {
  try {
    await api.updateTicket(id, p);
    invalidateData();
  } catch (e) {
    toastError(e);
  }
}

function TicketView({ d }: { d: TicketDetail }) {
  const t = d.ticket;
  const go = useNav((s) => s.go);
  const push = useToasts((s) => s.push);
  const [title, setTitle] = useState(t.title);
  useEffect(() => setTitle(t.title), [t.title]);
  // Narrow windows: the properties fold into a Details panel under the title.
  const narrow = useNarrow();
  const [details, setDetails] = useState(false);
  useEffect(() => {
    if (!narrow) return;
    function onKey(e: KeyboardEvent) {
      if (!pageKeyBusy(e) && matches(e, "ticket.labels")) setDetails(true);
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [narrow]);
  const due = t.due_date && !isClosed(t.status) ? dueLabel(t.due_date) : null;
  const aside = (
    <TicketAside d={d} onProject={() => go({ name: "project", id: t.project_id, view: "board" })} onDelete={remove} />
  );

  function saveTitle() {
    const v = title.trim();
    if (v && v !== t.title) void patch(t.id, { title: v });
    else setTitle(t.title);
  }

  async function remove() {
    const ok = await confirmDialog({
      title: `Delete ${t.key}?`,
      body: "The task disappears from every view. It stays in backups, and its key is never reused.",
      confirmLabel: "Delete task",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteTicket(t.id);
      invalidateData();
      push("info", `${t.key} deleted`);
      useNav.getState().back();
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <div className="ticket-layout">
      <div className="ticket-main">
        <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <span className={typeChip(t.type)}>{TYPE_LABEL[t.type]}</span>
            <span className="key">{t.key}</span>
            {t.blocked && <span className="chip chip-bad">Blocked</span>}
            {t.parked && <span className="chip chip-warn">Parked</span>}
            <UpdatedBadge ticketId={t.id} />
            <span style={{ flex: 1 }} />
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              onClick={() => {
                void navigator.clipboard?.writeText(t.key);
                push("info", `Copied ${t.key}`);
              }}
            >
              <Icon name="copy" small />
              Copy ID
            </button>
          </div>
          <label htmlFor="ticket-title" className="sr-only">
            Title
          </label>
          <input
            id="ticket-title"
            className="title-input"
            value={title}
            maxLength={200}
            onChange={(e) => setTitle(e.target.value)}
            onBlur={saveTitle}
            onKeyDown={(e) => {
              if (e.key === "Enter") (e.target as HTMLInputElement).blur();
              if (e.key === "Escape") {
                setTitle(t.title);
                (e.target as HTMLInputElement).blur();
              }
            }}
          />
        </div>
        {narrow && (
          <div className="ticket-chips">
            <span className="chip">{STATUS_LABEL[t.status]}</span>
            <span className="chip">{PRIORITY_LABEL[t.priority]}</span>
            {due && (
              <span className={due.cls} title={due.title}>
                {due.text}
              </span>
            )}
            {t.labels.length > 0 && <LabelChips labels={t.labels} />}
          </div>
        )}
        {narrow && (
          <details className="ticket-details" open={details} onToggle={(e) => setDetails(e.currentTarget.open)}>
            <summary>Details</summary>
            {aside}
          </details>
        )}
        <TicketBody d={d} />
      </div>
      {!narrow && aside}
    </div>
  );
}

function Prop({ label, htmlFor, children }: { label: string; htmlFor?: string; children: React.ReactNode }) {
  return (
    <div className="prop">
      {htmlFor ? (
        <label htmlFor={htmlFor} className="prop-label">
          {label}
        </label>
      ) : (
        <span className="prop-label">{label}</span>
      )}
      <div className="prop-value">{children}</div>
    </div>
  );
}

function TicketAside({ d, onProject, onDelete }: { d: TicketDetail; onProject: () => void; onDelete: () => void }) {
  const t = d.ticket;
  const projects = (useProjects().data ?? []).filter((p) => p.project.status !== "archived");
  const epics = useEpics(t.project_id).data ?? [];
  const releases = (useReleases(t.project_id).data ?? []).filter(
    (r) => r.release.status !== "shipped" || r.release.id === t.release_id,
  );
  const [estimate, setEstimate] = useState(formatMinutes(t.estimate_minutes));
  useEffect(() => setEstimate(formatMinutes(t.estimate_minutes)), [t.estimate_minutes]);
  const parsed = parseMinutes(estimate);

  async function changeProject(pid: string) {
    if (pid === t.project_id) return;
    const target = projects.find((p) => p.project.id === pid)?.project;
    const ok = await confirmDialog({
      title: `Move ${t.key} to ${target?.name ?? "another project"}?`,
      body: `It gets a new key in ${target?.key ?? "that project"}. ${t.key} is never reused. Its epic and release are cleared.`,
      confirmLabel: "Move task",
    });
    if (ok) await patch(t.id, { project_id: pid });
  }

  async function newEpic() {
    const title = await promptDialog({ title: "New epic", label: "Epic name", confirmLabel: "Create epic" });
    if (!title?.trim()) return;
    try {
      const color = PROJECT_COLORS[epics.length % PROJECT_COLORS.length];
      const e = await api.createEpic(t.project_id, title.trim(), color);
      await patch(t.id, { epic_id: e.id });
    } catch (err) {
      toastError(err);
    }
  }

  return (
    <aside className="ticket-aside" aria-label="Properties">
      <section>
        <h2 className="section-label" style={{ marginBottom: 8 }}>
          Properties
        </h2>
        <Prop label="Status" htmlFor="tp-status">
          <select
            id="tp-status"
            className="prop-select"
            value={t.status}
            onChange={(e) => {
              const s = e.target.value as TicketStatus;
              void (s === "cancelled" ? cancelTicket(t) : moveTicket(t, s));
            }}
          >
            {SETTABLE_STATUSES.map((s) => (
              <option key={s} value={s}>
                {STATUS_LABEL[s]}
              </option>
            ))}
          </select>
        </Prop>
        <Prop label="Priority" htmlFor="tp-priority">
          <select
            id="tp-priority"
            className="prop-select"
            value={t.priority}
            onChange={(e) => void patch(t.id, { priority: e.target.value as Priority })}
          >
            {PRIORITIES.map((p) => (
              <option key={p} value={p}>
                {PRIORITY_LABEL[p]}
              </option>
            ))}
          </select>
        </Prop>
        <Prop label="Type" htmlFor="tp-type">
          <select
            id="tp-type"
            className="prop-select"
            value={t.type}
            onChange={(e) => void patch(t.id, { type: e.target.value as TicketType })}
          >
            {TYPES.map((x) => (
              <option key={x} value={x}>
                {TYPE_LABEL[x]}
              </option>
            ))}
          </select>
        </Prop>
        <Prop label="Project" htmlFor="tp-project">
          <span style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
            <button type="button" className="sqs-btn" aria-label={`Open ${t.project_name}`} onClick={onProject}>
              <span className="sqs" style={{ background: t.project_color }} />
            </button>
            <select
              id="tp-project"
              className="prop-select"
              value={t.project_id}
              onChange={(e) => void changeProject(e.target.value)}
            >
              {projects.map((p) => (
                <option key={p.project.id} value={p.project.id}>
                  {p.project.name}
                </option>
              ))}
            </select>
          </span>
        </Prop>
        <Prop label="Epic" htmlFor="tp-epic">
          <select
            id="tp-epic"
            className="prop-select"
            value={t.epic_id ?? ""}
            onChange={(e) => {
              if (e.target.value === "__new") void newEpic();
              else void patch(t.id, { epic_id: e.target.value || null });
            }}
          >
            <option value="">None</option>
            {epics.map((e) => (
              <option key={e.id} value={e.id}>
                {e.title}
              </option>
            ))}
            <option value="__new">New epic…</option>
          </select>
        </Prop>
        {t.status === "cancelled" && (
          <Prop label="Reason">
            <span className="prop-reason">
              <span className="muted" style={{ fontSize: 13 }}>
                {t.cancel_reason ?? "No reason given"}
              </span>
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                aria-label="Edit the cancel reason"
                onClick={() => void editCancelReason(t)}
              >
                Edit
              </button>
            </span>
          </Prop>
        )}
        <Prop label="Release" htmlFor="tp-release">
          <select
            id="tp-release"
            className="prop-select"
            value={t.release_id ?? ""}
            onChange={(e) => void patch(t.id, { release_id: e.target.value || null })}
          >
            <option value="">None</option>
            {releases.map((r) => (
              <option key={r.release.id} value={r.release.id}>
                {r.release.name}
              </option>
            ))}
          </select>
        </Prop>
        <Prop label="Due" htmlFor="tp-due">
          <DueField id="tp-due" value={t.due_date} onChange={(v) => void patch(t.id, { due_date: v })} />
        </Prop>
        <Prop label="Estimate" htmlFor="tp-estimate">
          <input
            id="tp-estimate"
            className="prop-input mono"
            placeholder="2h"
            value={estimate}
            aria-invalid={parsed === undefined}
            onChange={(e) => setEstimate(e.target.value)}
            onBlur={() => {
              if (parsed === undefined) setEstimate(formatMinutes(t.estimate_minutes));
              else if (parsed !== t.estimate_minutes) void patch(t.id, { estimate_minutes: parsed });
            }}
            onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          />
        </Prop>
        <Prop label="Labels">
          <LabelPicker d={d} />
        </Prop>
        <Prop label="Blocked">
          <button
            type="button"
            className={t.blocked ? "toggle on" : "toggle"}
            role="switch"
            aria-checked={t.blocked}
            aria-label="Blocked"
            onClick={() => void patch(t.id, { blocked: !t.blocked })}
          />
        </Prop>
        <Prop label="Parked">
          <button
            type="button"
            className={t.parked ? "toggle on" : "toggle"}
            role="switch"
            aria-checked={t.parked}
            aria-label="Parked"
            onClick={() => void patch(t.id, { parked: !t.parked })}
          />
        </Prop>
      </section>
      <AsideExtras d={d} />
      {/* Away from Copy ID and the everyday controls; it still asks first. */}
      <div className="aside-danger">
        <button type="button" className="btn btn-sm btn-ghost btn-danger-text" onClick={onDelete}>
          <Icon name="trash" small />
          Delete task…
        </button>
      </div>
    </aside>
  );
}

/**
 * A due date that reads "None" when empty, like the other fields, instead of
 * the browser's blank date pattern. Clicking it opens the date picker.
 */
function DueField({ id, value, onChange }: { id: string; value: string | null; onChange: (v: string | null) => void }) {
  const [editing, setEditing] = useState(false);
  if (!value && !editing) {
    return (
      <button id={id} type="button" className="prop-select prop-empty" onClick={() => setEditing(true)}>
        None
      </button>
    );
  }
  return (
    <input
      id={id}
      type="date"
      className="prop-input"
      value={value ?? ""}
      autoFocus={editing}
      ref={(el) => {
        if (el && editing && !value) {
          try {
            el.showPicker?.();
          } catch {
            // Some engines refuse to open the picker here; the field is focused anyway.
          }
        }
      }}
      onChange={(e) => onChange(e.target.value || null)}
      onBlur={() => setEditing(false)}
    />
  );
}

function LabelPicker({ d }: { d: TicketDetail }) {
  const t = d.ticket;
  const all = useLabels(t.project_id).data ?? [];
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const selected = new Set(t.labels.map((l) => l.id));

  // L opens or closes the label list.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (pageKeyBusy(e)) return;
      if (matches(e, "ticket.labels")) {
        e.preventDefault();
        setOpen((o) => !o);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  async function toggle(id: string) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    try {
      await api.setTicketLabels(t.id, [...next]);
      invalidateData();
    } catch (e) {
      toastError(e);
    }
  }

  async function create(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    try {
      const used = new Set(all.map((x) => x.color.toUpperCase()));
      const color = LABEL_COLORS.find((c) => !used.has(c)) ?? LABEL_COLORS[all.length % LABEL_COLORS.length];
      const l = await api.createLabel(t.project_id, name.trim(), color);
      await api.setTicketLabels(t.id, [...selected, l.id]);
      setName("");
      invalidateData();
    } catch (err) {
      toastError(err);
    }
  }

  return (
    <div className="label-picker">
      <div style={{ display: "flex", gap: 4, flexWrap: "wrap", alignItems: "center" }}>
        {t.labels.map((l) => (
          <LabelChip key={l.id} l={l} small />
        ))}
        <button
          type="button"
          className="btn btn-sm btn-ghost"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          title="Labels (L)"
        >
          {t.labels.length ? "Edit" : "Add"}
        </button>
      </div>
      {open && (
        <div className="popover" role="group" aria-label="Labels">
          {all.map((l) => (
            <label key={l.id} className="check-row">
              <input type="checkbox" className="check" checked={selected.has(l.id)} onChange={() => void toggle(l.id)} />
              <LabelChip l={l} small />
            </label>
          ))}
          {all.length === 0 && <p className="note">This project has no labels yet.</p>}
          <form onSubmit={create} style={{ display: "flex", gap: 6, marginTop: 6 }}>
            <input
              className="input input-sm"
              placeholder="New label"
              aria-label="New label name"
              value={name}
              maxLength={30}
              onChange={(e) => setName(e.target.value)}
            />
            <button type="submit" className="btn btn-sm" disabled={!name.trim()}>
              Add
            </button>
          </form>
          <button
            type="button"
            className="link-btn"
            style={{ marginTop: 6, fontSize: 12 }}
            onClick={() => useUi.getState().openLabels(t.project_id)}
          >
            Manage {t.project_name} labels
          </button>
        </div>
      )}
    </div>
  );
}

/** Attachments: files attached here or pasted into the editor. */
function AsideExtras({ d }: { d: TicketDetail }) {
  const t = d.ticket;
  const [busy, setBusy] = useState(false);

  async function attach() {
    const picked = await openDialog({ multiple: true, title: `Attach files to ${t.key}` });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    if (!paths.length) return;
    setBusy(true);
    for (const path of paths) {
      try {
        await api.attachFile(t.id, path);
      } catch (e) {
        toastError(e);
      }
    }
    setBusy(false);
    invalidateData();
  }

  async function saveCopy(a: Attachment) {
    const path = await saveDialog({ defaultPath: a.filename, title: "Save a copy" });
    if (!path) return;
    try {
      await api.saveAttachment(a.id, path);
    } catch (e) {
      toastError(e);
    }
  }

  async function remove(a: Attachment) {
    const ok = await confirmDialog({
      title: `Remove ${a.filename}?`,
      body: "Images in the description or comments that use it stop showing until the file is attached again.",
      confirmLabel: "Remove",
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteAttachment(a.id);
      invalidateData();
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <section aria-label="Attachments">
      <div style={{ display: "flex", alignItems: "center", marginBottom: 8 }}>
        <h2 className="section-label" style={{ flex: 1 }}>
          Attachments
        </h2>
        <button type="button" className="btn btn-sm btn-ghost" disabled={busy} onClick={() => void attach()}>
          <Icon name="paperclip" small />
          {busy ? "Attaching…" : "Attach"}
        </button>
      </div>
      {d.attachments.length === 0 ? (
        <p className="note">Attach files, or paste images into the description.</p>
      ) : (
        <ul className="att-list">
          {d.attachments.map((a) => (
            <li key={a.id}>
              {a.mime.startsWith("image/") ? (
                <img className="att-thumb" src={blobUrl(a.sha256)} alt="" loading="lazy" />
              ) : (
                <span className="att-thumb att-file" aria-hidden="true">
                  <Icon name="paperclip" small />
                </span>
              )}
              <span className="att-name" title={a.filename}>
                {a.filename}
              </span>
              <span className="faint">{formatBytes(a.size)}</span>
              <button
                type="button"
                className="btn btn-ghost btn-sm btn-icon"
                aria-label={`Save a copy of ${a.filename}`}
                onClick={() => void saveCopy(a)}
              >
                <Icon name="download" small />
              </button>
              <button
                type="button"
                className="btn btn-ghost btn-sm btn-icon"
                aria-label={`Remove ${a.filename}`}
                onClick={() => void remove(a)}
              >
                <Icon name="trash" small />
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
