// Inbox (captures waiting for triage) and Parking lot (tickets set aside).
// Neither appears on boards or in Today's suggestions.
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketSummary } from "../bindings/TicketSummary";
import { confirmDialog } from "../components/Dialog";
import { EmptyState } from "../components/EmptyState";
import { Icon } from "../components/Icon";
import { MoreMenu } from "../components/MoreMenu";
import { STATUS_LABEL, statusChip, timeAgo } from "../lib/format";
import { moveTicket } from "../lib/moves";
import { useNav } from "../store/nav";
import { invalidateData, useProjects, useTickets } from "../store/queries";
import { toastError, useToasts } from "../store/toast";
import { matches } from "../lib/shortcuts";


async function patch(t: TicketSummary, p: Parameters<typeof api.updateTicket>[1], done?: string) {
  try {
    await api.updateTicket(t.id, p);
    invalidateData();
    if (done) useToasts.getState().push("info", done);
  } catch (e) {
    toastError(e);
  }
}

async function remove(t: TicketSummary) {
  const ok = await confirmDialog({
    title: `Delete ${t.key}?`,
    body: `"${t.title}" disappears from every view. Its key is never reused.`,
    confirmLabel: "Delete",
    danger: true,
  });
  if (!ok) return;
  try {
    await api.deleteTicket(t.id);
    invalidateData();
  } catch (e) {
    toastError(e);
  }
}

function ProjectSelect({ t }: { t: TicketSummary }) {
  const projects = (useProjects().data ?? []).filter((p) => p.project.status !== "archived");
  return (
    <select
      className="filter-select"
      aria-label={`Project for ${t.key}`}
      value={t.project_id}
      onChange={async (e) => {
        const target = projects.find((p) => p.project.id === e.target.value)?.project;
        if (!target) return;
        await patch(t, { project_id: target.id }, `Moved to ${target.name}. It has a new key.`);
      }}
    >
      {projects.map((p) => (
        <option key={p.project.id} value={p.project.id}>
          {p.project.name}
        </option>
      ))}
    </select>
  );
}

const TRIAGE_TARGETS: { status: TicketStatus; label: string }[] = [
  { status: "todo", label: "Ready" },
  { status: "backlog", label: "Backlog" },
];

/** Sends an Inbox item on, then offers Undo, so a misclick costs nothing. */
async function sendTo(t: TicketSummary, status: TicketStatus) {
  const moved = await moveTicket(t, status);
  if (!moved) return;
  useToasts.getState().push("info", `Sent ${t.key} to ${STATUS_LABEL[status]} in ${moved.project_name}`, {
    actions: [{ label: "Undo", run: () => void moveTicket(moved, "inbox") }],
  });
}

async function park(t: TicketSummary) {
  try {
    await api.updateTicket(t.id, { parked: true });
    invalidateData();
    useToasts.getState().push("info", `${t.key} parked`, {
      actions: [{ label: "Undo", run: () => void patch(t, { parked: false }) }],
    });
  } catch (e) {
    toastError(e);
  }
}

export function InboxScreen() {
  const q = useTickets({ statuses: ["inbox"], parked: false });
  const go = useNav((s) => s.go);
  const items = [...(q.data ?? [])].sort((a, b) => b.created_at - a.created_at);
  const [selected, setSelected] = useState(0);
  const listRef = useRef<HTMLUListElement>(null);
  // Focus the selected row when the Inbox opens and after each triage, so
  // the keys work straight away and the next row is ready.
  const wantFocus = useRef(true);
  const ids = items.map((t) => t.id).join(",");
  useEffect(() => {
    if (!wantFocus.current || items.length === 0) return;
    const rows = listRef.current?.querySelectorAll<HTMLElement>(":scope > li");
    const row = rows?.[Math.min(selected, items.length - 1)];
    if (row) {
      row.focus();
      wantFocus.current = false;
    }
    // Runs when the list itself changes, not on every selection move.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids]);

  function triaged<T>(p: Promise<T>) {
    wantFocus.current = true;
    void p;
  }

  function onKey(e: React.KeyboardEvent, t: TicketSummary, i: number) {
    if (e.target !== e.currentTarget) return;
    const key = e.key.toLowerCase();
    if (key === "arrowdown" || matches(e, "inbox.next")) {
      e.preventDefault();
      setSelected(Math.min(items.length - 1, i + 1));
      (e.currentTarget.nextElementSibling as HTMLElement | null)?.focus();
    } else if (key === "arrowup" || matches(e, "inbox.prev")) {
      e.preventDefault();
      setSelected(Math.max(0, i - 1));
      (e.currentTarget.previousElementSibling as HTMLElement | null)?.focus();
    } else if (key === "enter") go({ name: "ticket", id: t.id });
    else if (matches(e, "inbox.ready")) triaged(sendTo(t, "todo"));
    else if (matches(e, "inbox.backlog")) triaged(sendTo(t, "backlog"));
    else if (matches(e, "inbox.park")) triaged(park(t));
    else if (matches(e, "inbox.delete")) triaged(remove(t));
  }

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1 className="page-title">Inbox</h1>
          <p className="page-sub muted">
            Quick captures land here. Send each one to Ready or Backlog, park it, or delete it.
          </p>
        </div>
        <button type="button" className="btn btn-sm" onClick={() => void api.openCapture().catch(toastError)}>
          <Icon name="bolt" small />
          Quick capture
        </button>
      </div>
      <section className="card" style={{ overflow: "hidden" }}>
        {q.isSuccess && items.length === 0 ? (
          <EmptyState icon="inbox" title="Inbox is empty">
            Use the quick capture shortcut from any app to note an idea without leaving what you are doing.
          </EmptyState>
        ) : (
          <>
            <ul className="triage-list" aria-label="Inbox items" ref={listRef}>
              {items.map((t, i) => (
                <li
                  key={t.id}
                  className="triage-item"
                  tabIndex={i === Math.min(selected, items.length - 1) ? 0 : -1}
                  aria-label={`${t.key} ${t.title}`}
                  onFocus={() => setSelected(i)}
                  onKeyDown={(e) => onKey(e, t, i)}
                >
                  <div className="triage-main">
                    <button type="button" className="link-btn triage-title" onClick={() => go({ name: "ticket", id: t.id })}>
                      {t.title}
                    </button>
                    <div className="faint triage-meta">
                      <span className="key">{t.key}</span> · Captured {timeAgo(t.created_at).toLowerCase()}
                    </div>
                  </div>
                  <ProjectSelect t={t} />
                  <div className="triage-actions">
                    {/* One choice per row: where this item goes next. */}
                    <div className="seg" role="group" aria-label={`Send ${t.key} to`}>
                      {TRIAGE_TARGETS.map((x) => (
                        <button
                          key={x.status}
                          type="button"
                          aria-label={`Move ${t.key} to ${x.label}`}
                          onClick={() => triaged(sendTo(t, x.status))}
                        >
                          {x.label}
                        </button>
                      ))}
                      <button type="button" aria-label={`Park ${t.key}`} onClick={() => triaged(park(t))}>
                        Park
                      </button>
                    </div>
                    <MoreMenu
                      small
                      label={`More actions for ${t.key}`}
                      items={[{ label: "Delete…", danger: true, run: () => triaged(remove(t)) }]}
                    />
                  </div>
                </li>
              ))}
            </ul>
          </>
        )}
      </section>
    </div>
  );
}

export function ParkingScreen() {
  const q = useTickets({ parked: true });
  const go = useNav((s) => s.go);
  const items = [...(q.data ?? [])].sort((a, b) => b.updated_at - a.updated_at);
  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1 className="page-title">Parking lot</h1>
          <p className="page-sub muted">
            Parked tasks stay off the boards and out of Today's suggestions. Unpark one to bring it back where it was.
          </p>
        </div>
      </div>
      <section className="card" style={{ overflow: "hidden" }}>
        {q.isSuccess && items.length === 0 ? (
          <EmptyState icon="parking" title="Nothing parked">
            Park a task to set it aside without losing it.
          </EmptyState>
        ) : (
          <ul className="triage-list" aria-label="Parked tasks">
            {items.map((t) => (
              <li key={t.id} className="triage-item">
                <div className="triage-main">
                  <button type="button" className="link-btn triage-title" onClick={() => go({ name: "ticket", id: t.id })}>
                    {t.title}
                  </button>
                  <div className="faint triage-meta">
                    <span className="key">{t.key}</span> · <span className="sqs" style={{ background: t.project_color }} />{" "}
                    {t.project_name} · parked {timeAgo(t.updated_at).toLowerCase()}
                  </div>
                </div>
                <span className={statusChip(t.status)}>{STATUS_LABEL[t.status]}</span>
                <div className="triage-actions">
                  <button
                    type="button"
                    className="btn btn-sm"
                    aria-label={`Unpark ${t.key}`}
                    onClick={() => void patch(t, { parked: false }, `${t.key} is back in ${STATUS_LABEL[t.status]}`)}
                  >
                    Unpark
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm btn-ghost btn-icon"
                    aria-label={`Delete ${t.key}`}
                    onClick={() => void remove(t)}
                  >
                    <Icon name="trash" small />
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
