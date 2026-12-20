// Display helpers shared by every screen.
import type { HealthLevel } from "../bindings/HealthLevel";
import type { Priority } from "../bindings/Priority";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketType } from "../bindings/TicketType";

export const STATUS_LABEL: Record<TicketStatus, string> = {
  inbox: "Inbox",
  backlog: "Backlog",
  todo: "Ready",
  in_progress: "In progress",
  review: "Review",
  done: "Done",
  cancelled: "Cancelled",
};

/** Board stages, left to right. Backlog lives on the Backlog page; Inbox is triaged separately. */
export const BOARD_STATUSES: TicketStatus[] = ["todo", "in_progress", "review", "done"];
export const ALL_STATUSES: TicketStatus[] = ["inbox", "backlog", ...BOARD_STATUSES];
/** Unfinished work: what a project's Backlog page lists. */
export const OPEN_STATUSES: TicketStatus[] = ["backlog", "todo", "in_progress", "review"];
/** Statuses a ticket can be set to by hand, Cancelled included. */
export const SETTABLE_STATUSES: TicketStatus[] = [...ALL_STATUSES, "cancelled"];

export const isClosed = (s: TicketStatus) => s === "done" || s === "cancelled";

export const STATUS_COLOR: Record<TicketStatus, string> = {
  inbox: "var(--accent)",
  backlog: "var(--paused)",
  todo: "#4A5565",
  in_progress: "var(--info)",
  review: "var(--accent)",
  done: "var(--ok)",
  cancelled: "var(--faint)",
};

export function statusChip(s: TicketStatus): string {
  switch (s) {
    case "in_progress":
      return "chip chip-info";
    case "review":
      return "chip chip-accent";
    case "done":
      return "chip chip-ok";
    case "inbox":
    case "cancelled":
      return "chip chip-line";
    default:
      return "chip";
  }
}

export const PRIORITIES: Priority[] = ["urgent", "high", "medium", "low"];
export const PRIORITY_LABEL: Record<Priority, string> = {
  urgent: "Urgent",
  high: "High",
  medium: "Medium",
  low: "Low",
};
export const PRIORITY_COLOR: Record<Priority, string> = {
  urgent: "var(--bad)",
  high: "var(--warn)",
  medium: "var(--muted)",
  low: "var(--faint)",
};

export const TYPES: TicketType[] = ["task", "bug", "feature", "chore"];
export const TYPE_LABEL: Record<TicketType, string> = {
  task: "Task",
  bug: "Bug",
  feature: "Feature",
  chore: "Chore",
};
export function typeChip(t: TicketType): string {
  switch (t) {
    case "bug":
      return "chip chip-bad";
    case "feature":
      return "chip chip-accent";
    case "chore":
      return "chip chip-line";
    default:
      return "chip";
  }
}

export const HEALTH_LABEL: Record<HealthLevel, string> = {
  good: "On track",
  watch: "Watch",
  at_risk: "At risk",
};
export function healthChip(h: HealthLevel): string {
  return h === "good" ? "chip chip-ok" : h === "watch" ? "chip chip-warn" : "chip chip-bad";
}

/** 150 → "2h 30m", 45 → "45m", null → "". */
export function formatMinutes(m: number | null | undefined): string {
  if (m == null) return "";
  const h = Math.floor(m / 60);
  const r = m % 60;
  if (h && r) return `${h}h ${r}m`;
  if (h) return `${h}h`;
  return `${r}m`;
}

/**
 * Parses "2h 30m", "2h30", "90m", "1.5h", "1:30" or a bare number of hours.
 * Returns null for empty input and undefined for input it cannot read.
 */
export function parseMinutes(input: string): number | null | undefined {
  const s = input.trim().toLowerCase();
  if (!s) return null;
  const colon = /^(\d+):(\d{1,2})$/.exec(s);
  if (colon) return Number(colon[1]) * 60 + Number(colon[2]);
  const hm = /^(?:(\d+(?:\.\d+)?)\s*h)?\s*(?:(\d+)\s*m?)?$/.exec(s);
  if (hm && (hm[1] || hm[2])) {
    const h = hm[1] ? Number(hm[1]) : 0;
    const m = hm[2] ? Number(hm[2]) : 0;
    // A bare number means hours ("2" → 2h); "2h30" means 2h 30m.
    if (!hm[1] && !s.endsWith("m")) return Math.round(m * 60);
    return Math.round(h * 60 + m);
  }
  return undefined;
}

/** Local date as YYYY-MM-DD. */
export function isoDate(d: Date = new Date()): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

/**
 * Label and chip style for a due date: danger once overdue, warning when
 * due within 3 days, plain after that.
 */
export function dueLabel(due: string, today = isoDate()): { text: string; cls: string; title: string } {
  const d = new Date(`${due}T00:00:00`);
  const t = new Date(`${today}T00:00:00`);
  const days = Math.round((d.getTime() - t.getTime()) / 86_400_000);
  const pretty = d.toLocaleDateString(undefined, { day: "numeric", month: "short" });
  const title = `Due ${d.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric" })}`;
  if (days < -1) return { text: `${-days} days overdue`, cls: "chip chip-bad", title };
  if (days === -1) return { text: "Due yesterday", cls: "chip chip-bad", title };
  if (days === 0) return { text: "Due today", cls: "chip chip-warn", title };
  if (days === 1) return { text: "Tomorrow", cls: "chip chip-warn", title };
  if (days <= 3) return { text: d.toLocaleDateString(undefined, { weekday: "short" }), cls: "chip chip-warn", title };
  if (days < 7) return { text: d.toLocaleDateString(undefined, { weekday: "short" }), cls: "chip", title };
  return { text: pretty, cls: "chip", title };
}

/** "2h ago", "Yesterday, 21:14", "5 Dec". */
export function timeAgo(ms: number, now = Date.now()): string {
  const diff = Math.max(0, now - ms);
  const min = Math.round(diff / 60_000);
  if (min < 1) return "Just now";
  if (min < 60) return `${min}m ago`;
  const h = Math.round(min / 60);
  if (h < 24) return `${h}h ago`;
  const d = new Date(ms);
  const yesterday = new Date(now);
  yesterday.setDate(yesterday.getDate() - 1);
  const time = d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  if (d.toDateString() === yesterday.toDateString()) return `Yesterday, ${time}`;
  return d.toLocaleDateString(undefined, { day: "numeric", month: "short" });
}

/** Monday 00:00 of this week, local time, in UTC ms. */
export function startOfWeek(now = new Date()): number {
  const d = new Date(now);
  const day = (d.getDay() + 6) % 7;
  d.setHours(0, 0, 0, 0);
  d.setDate(d.getDate() - day);
  return d.getTime();
}

export const PROJECT_COLORS = ["#4B4FD8", "#0F6E62", "#A8441A", "#0B5FBD", "#9A4D00", "#7A3FB0", "#BB2F0A", "#3A3A40"];

/** "agent:Claude" → "Claude", "me" → "You", "cli" → "CLI". */
export function agentName(actor: string): string {
  if (actor.startsWith("agent:")) return actor.slice(6);
  if (actor === "me" || actor === "user") return "You";
  return actor === "cli" ? "CLI" : "NexTaskSpace";
}
