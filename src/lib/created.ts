// Shared bookkeeping for tickets made in the UI: the merged "N tasks
// created" toast with one Undo for the batch, and the last project used,
// which new-task dialogs preselect.
import { api } from "../api";
import type { ProjectWithStats } from "../bindings/ProjectWithStats";
import type { TicketSummary } from "../bindings/TicketSummary";
import { useNav } from "../store/nav";
import { invalidateData } from "../store/queries";
import { toastError, useToasts, type Toast } from "../store/toast";

const LAST_PROJECT = "nts.lastProject";

export function rememberProject(id: string) {
  try {
    localStorage.setItem(LAST_PROJECT, id);
  } catch {
    // Storage unavailable: preselection just falls back to the first project.
  }
}

/**
 * The project a new task should start in: the wanted one if it is active,
 * else the last one used if that is active, else the first active project.
 */
export function pickActiveProject(projects: ProjectWithStats[], wanted?: string): string {
  const active = projects.filter((p) => p.project.status === "active");
  const isActive = (id: string | null | undefined) => !!id && active.some((p) => p.project.id === id);
  if (isActive(wanted)) return wanted as string;
  let last: string | null = null;
  try {
    last = localStorage.getItem(LAST_PROJECT);
  } catch {
    last = null;
  }
  if (isActive(last)) return last as string;
  return active[0]?.project.id ?? projects[0]?.project.id ?? "";
}

/** Active projects first, most recently used on top; paused after. */
export function orderForPicker(projects: ProjectWithStats[]) {
  let last: string | null = null;
  try {
    last = localStorage.getItem(LAST_PROJECT);
  } catch {
    last = null;
  }
  const active = projects.filter((p) => p.project.status === "active");
  active.sort((a, b) => (a.project.id === last ? -1 : b.project.id === last ? 1 : 0));
  const paused = projects.filter((p) => p.project.status === "paused");
  return { active, paused };
}

type Batch = { tickets: { id: string; key: string }[] };
const GROUP = "created";
let batch: Batch = { tickets: [] };

/** Shows "PG-4 created", or merges into "3 tasks created" when made in a row. */
export function notifyCreated(t: TicketSummary, verb = "created") {
  const toasts = useToasts.getState();
  const current: Toast | null = toasts.toast;
  if (!current || current.group !== GROUP) batch = { tickets: [] };
  batch.tickets.push({ id: t.id, key: t.key });
  const mine = batch;
  const n = mine.tickets.length;
  const first = mine.tickets[0].key;
  const last = mine.tickets[n - 1].key;
  toasts.upsert(GROUP, () => ({
    kind: "info",
    text: n === 1 ? `${t.key} ${verb}` : `${n} tasks ${verb}`,
    detail: n === 1 ? undefined : `${first} to ${last}`,
    actions: [
      ...(n === 1 ? [{ label: "View", run: () => useNav.getState().go({ name: "ticket", id: t.id }) }] : []),
      { label: n === 1 ? "Undo" : "Undo all", run: () => void undoBatch(mine) },
    ],
  }));
}

async function undoBatch(b: Batch) {
  try {
    for (const t of b.tickets) await api.deleteTicket(t.id);
    invalidateData();
    useToasts.getState().push("info", b.tickets.length === 1 ? `${b.tickets[0].key} removed` : `${b.tickets.length} tasks removed`);
  } catch (e) {
    toastError(e);
  }
}
