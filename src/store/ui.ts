// Which overlay is open: command palette, create-ticket, project and shortcuts dialogs.
import { create } from "zustand";
import type { Priority } from "../bindings/Priority";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketType } from "../bindings/TicketType";
import type { SettingsTab } from "./nav";

export type NewTicketDefaults = {
  projectId?: string;
  status?: TicketStatus;
  title?: string;
  /** A custom board column of the project, inside `status`. */
  boardColumnId?: string;
  /** Created in this epic (from an epic's page or a board lane). */
  epicId?: string;
  /** Put in this release once created (from a release's page). */
  releaseId?: string;
  /** From a board lane grouped by priority or type. */
  priority?: Priority;
  type?: TicketType;
};

type UiState = {
  paletteOpen: boolean;
  /** "capture": opened with Ctrl+Shift+N, worded for sending a thought to the Inbox. */
  paletteMode: "search" | "capture";
  newTicket: NewTicketDefaults | null;
  /** null: closed; "new": create; otherwise the id of the project to edit. */
  projectDialog: string | null;
  shortcutsOpen: boolean;
  /** The project whose label manager is open. */
  labelsFor: string | null;
  /** Workspace export or import asked for by shortcut or palette; the Backup tab runs it. */
  transfer: "export" | "import" | null;
  requestTransfer: (t: "export" | "import" | null) => void;
  openLabels: (projectId: string) => void;
  closeLabels: () => void;
  /** The one project whose links are shown in the sidebar (remembered). */
  openProjectId: string | null;
  setOpenProject: (id: string | null) => void;
  openPalette: (mode?: "search" | "capture") => void;
  closePalette: () => void;
  openNewTicket: (d?: NewTicketDefaults) => void;
  closeNewTicket: () => void;
  openProjectDialog: (id: string | "new") => void;
  closeProjectDialog: () => void;
  openShortcuts: () => void;
  closeShortcuts: () => void;
  /** The Settings dialog and its tab; null when closed. */
  settingsTab: SettingsTab | null;
  openSettings: (tab?: SettingsTab) => void;
  closeSettings: () => void;
  /** A task to open on its History tab next (after a sync note's link). */
  historyFor: string | null;
  setHistoryFor: (id: string | null) => void;
  /** The account menu behind your name at the foot of the sidebar. */
  accountOpen: boolean;
  setAccountOpen: (open: boolean) => void;
  /** Narrow windows: the sidebar, open as a drawer over the page. */
  drawerOpen: boolean;
  setDrawerOpen: (open: boolean) => void;
  /** Medium windows: keep the full sidebar instead of the icon rail (remembered). */
  sidebarPinned: boolean;
  setSidebarPinned: (pinned: boolean) => void;
};

const OPEN_PROJECT = "nts.openProject";
const SIDEBAR_PINNED = "nts.sidebarPinned";

function storedPinned(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_PINNED) === "1";
  } catch {
    return false;
  }
}

function storedOpenProject(): string | null {
  try {
    return localStorage.getItem(OPEN_PROJECT);
  } catch {
    return null;
  }
}

export const useUi = create<UiState>((set) => ({
  openProjectId: storedOpenProject(),
  setOpenProject: (id) => {
    try {
      if (id) localStorage.setItem(OPEN_PROJECT, id);
      else localStorage.removeItem(OPEN_PROJECT);
    } catch {
      // Not remembered across restarts; still works for this session.
    }
    set({ openProjectId: id });
  },
  paletteOpen: false,
  paletteMode: "search",
  newTicket: null,
  projectDialog: null,
  shortcutsOpen: false,
  labelsFor: null,
  transfer: null,
  requestTransfer: (transfer) => set({ transfer, paletteOpen: false, drawerOpen: false }),
  openLabels: (projectId) => set({ labelsFor: projectId, paletteOpen: false, drawerOpen: false }),
  closeLabels: () => set({ labelsFor: null }),
  openPalette: (mode = "search") => set({ paletteOpen: true, paletteMode: mode, drawerOpen: false }),
  closePalette: () => set({ paletteOpen: false }),
  openNewTicket: (d) => set({ newTicket: d ?? {}, paletteOpen: false, drawerOpen: false }),
  closeNewTicket: () => set({ newTicket: null }),
  openProjectDialog: (id) => set({ projectDialog: id, paletteOpen: false, drawerOpen: false }),
  closeProjectDialog: () => set({ projectDialog: null }),
  openShortcuts: () => set({ shortcutsOpen: true, paletteOpen: false, drawerOpen: false }),
  closeShortcuts: () => set({ shortcutsOpen: false }),
  settingsTab: null,
  openSettings: (tab = "general") => set({ settingsTab: tab, paletteOpen: false, accountOpen: false, drawerOpen: false }),
  closeSettings: () => set({ settingsTab: null, transfer: null }),
  historyFor: null,
  setHistoryFor: (historyFor) => set({ historyFor }),
  accountOpen: false,
  setAccountOpen: (accountOpen) => set({ accountOpen, paletteOpen: false }),
  drawerOpen: false,
  setDrawerOpen: (drawerOpen) => set({ drawerOpen }),
  sidebarPinned: storedPinned(),
  setSidebarPinned: (sidebarPinned) => {
    try {
      if (sidebarPinned) localStorage.setItem(SIDEBAR_PINNED, "1");
      else localStorage.removeItem(SIDEBAR_PINNED);
    } catch {
      // Remembered for this session only.
    }
    set({ sidebarPinned });
  },
}));
