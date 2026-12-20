// Swimlanes on a project board: horizontal rows that group the cards by
// epic, priority or type. Dropping a card into another lane sets that field.
// The choice is a view setting, kept per project on this computer.
import type { Epic } from "../bindings/Epic";
import type { TicketPatch } from "../bindings/TicketPatch";
import type { TicketSummary } from "../bindings/TicketSummary";
import type { NewTicketDefaults } from "../store/ui";
import { PRIORITIES, PRIORITY_COLOR, PRIORITY_LABEL, TYPES, TYPE_LABEL } from "./format";

export type LaneMode = "none" | "epic" | "priority" | "type";

export const LANE_MODES: { mode: LaneMode; label: string }[] = [
  { mode: "none", label: "None" },
  { mode: "epic", label: "Epic" },
  { mode: "priority", label: "Priority" },
  { mode: "type", label: "Type" },
];

export interface Lane {
  key: string;
  title: string;
  color: string;
  /** Whether a card belongs in this lane. */
  match: (t: Pick<TicketSummary, "epic_id" | "priority" | "type">) => boolean;
  /** What a card dropped into this lane gets. */
  patch: TicketPatch;
  /** What a task made with the lane's + starts with. */
  defaults: Pick<NewTicketDefaults, "epicId" | "priority" | "type">;
}

const TYPE_COLOR: Record<string, string> = {
  feature: "var(--accent)",
  bug: "var(--bad)",
  task: "var(--info)",
  chore: "var(--faint)",
};

/**
 * The lanes for a mode, top to bottom. Epic lanes are the active epics, then
 * any finished epic that still has cards on the board, then "No epic".
 */
export function buildLanes(mode: LaneMode, epics: Epic[], cards: Pick<TicketSummary, "epic_id">[]): Lane[] {
  switch (mode) {
    case "none":
      return [];
    case "epic": {
      const used = new Set(cards.map((c) => c.epic_id));
      const shown = epics.filter((e) => e.status === "active" || used.has(e.id));
      return [
        ...shown.map((e) => ({
          key: e.id,
          title: e.title,
          color: e.color,
          match: (t: Pick<TicketSummary, "epic_id">) => t.epic_id === e.id,
          patch: { epic_id: e.id },
          defaults: { epicId: e.id },
        })),
        {
          key: "no-epic",
          title: "No epic",
          color: "var(--line-strong)",
          // A card whose epic is not shown still has to appear somewhere.
          match: (t) => !t.epic_id || !shown.some((e) => e.id === t.epic_id),
          patch: { epic_id: null },
          defaults: {},
        },
      ];
    }
    case "priority":
      return PRIORITIES.map((p) => ({
        key: p,
        title: PRIORITY_LABEL[p],
        color: PRIORITY_COLOR[p],
        match: (t) => t.priority === p,
        patch: { priority: p },
        defaults: { priority: p },
      }));
    case "type":
      return TYPES.map((ty) => ({
        key: ty,
        title: TYPE_LABEL[ty],
        color: TYPE_COLOR[ty],
        match: (t) => t.type === ty,
        patch: { type: ty },
        defaults: { type: ty },
      }));
  }
}

/** The card's own value of the lane field, to put back on Undo. */
export function lanePatchOf(mode: LaneMode, t: Pick<TicketSummary, "epic_id" | "priority" | "type">): TicketPatch {
  if (mode === "epic") return { epic_id: t.epic_id };
  if (mode === "priority") return { priority: t.priority };
  if (mode === "type") return { type: t.type };
  return {};
}

const KEY = "nts.boardLanes.";

export function loadLaneMode(projectId: string): LaneMode {
  try {
    const v = localStorage.getItem(KEY + projectId);
    return LANE_MODES.some((m) => m.mode === v) ? (v as LaneMode) : "none";
  } catch {
    return "none";
  }
}

export function saveLaneMode(projectId: string, mode: LaneMode) {
  try {
    if (mode === "none") localStorage.removeItem(KEY + projectId);
    else localStorage.setItem(KEY + projectId, mode);
  } catch {
    // A view setting: losing it is harmless.
  }
}
