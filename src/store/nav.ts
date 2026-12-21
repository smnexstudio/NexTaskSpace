import { create } from "zustand";

import type { DueFilter } from "../bindings/DueFilter";

export type SettingsTab = "backup" | "sync" | "agents" | "cli" | "keys" | "general";
export type ProjectView = "overview" | "board" | "list" | "epics" | "releases" | "calendar" | "reports";

export type Route =
  | { name: "today" }
  | { name: "board" }
  | { name: "list"; due?: DueFilter }
  | { name: "inbox" }
  | { name: "parking" }
  | { name: "history" }
  | { name: "notes" }
  | { name: "calendar" }
  | { name: "reports" }
  | { name: "project"; id: string; view: ProjectView; epicId?: string; releaseId?: string; due?: DueFilter }
  | { name: "ticket"; id: string };

type NavState = {
  route: Route;
  history: Route[];
  /** Asked before leaving the current screen; resolves false to stay. */
  guard: (() => Promise<boolean>) | null;
  go: (route: Route) => void;
  back: () => void;
};

export const useNav = create<NavState>((set, get) => {
  const leave = (then: () => void) => {
    const guard = get().guard;
    if (!guard) return then();
    void guard().then((ok) => ok && then());
  };
  return {
    route: { name: "today" },
    history: [],
    guard: null,
    go: (route) => leave(() => set({ route, history: [...get().history.slice(-30), get().route] })),
    back: () =>
      leave(() => {
        const h = get().history;
        const prev = h[h.length - 1];
        if (prev) set({ route: prev, history: h.slice(0, -1) });
      }),
  };
});

export const PROJECT_VIEW_TITLE: Record<ProjectView, string> = {
  overview: "Overview",
  board: "Board",
  list: "Backlog",
  epics: "Epics",
  releases: "Releases",
  calendar: "Calendar",
  reports: "Reports",
};

/** Title shown in the top bar breadcrumb for routes that are not about one project or ticket. */
export function routeTitle(route: Route): string {
  switch (route.name) {
    case "today":
      return "Today";
    case "board":
      return "All projects";
    case "list":
      return "All tasks";
    case "inbox":
      return "Inbox";
    case "parking":
      return "Parking lot";
    case "history":
      return "History";
    case "notes":
      return "Notes";
    case "calendar":
      return "Calendar";
    case "reports":
      return "Reports";
    case "project":
      return PROJECT_VIEW_TITLE[route.view];
    case "ticket":
      return "Task";
  }
}

// The browser tests (tests/) open screens directly through the store. Dev
// server only: production builds drop this.
if (import.meta.env.DEV && typeof window !== "undefined") {
  (window as unknown as { __nav?: typeof useNav }).__nav = useNav;
}
