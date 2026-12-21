import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { CommandPalette } from "./components/CommandPalette";
import { ConfirmHost, PromptHost } from "./components/Dialog";
import { NewTicketDialog } from "./components/NewTicketDialog";
import { ProjectDialog } from "./components/ProjectDialog";
import { ShortcutsDialog } from "./components/ShortcutsDialog";
import { LabelManagerHost } from "./components/LabelManager";
import { Sidebar } from "./components/Sidebar";
import { Toasts } from "./components/Toasts";
import { TopBar } from "./components/TopBar";
import { BoardScreen } from "./screens/BoardScreen";
import { ListScreen } from "./screens/ListScreen";
import { EpicScreen, EpicsScreen, ProjectOverviewScreen, ReleaseScreen, ReleasesScreen } from "./screens/ProjectScreens";
import { HistoryScreen } from "./screens/HistoryScreen";
import { api } from "./api";
import { NotesScreen, focusNote } from "./notes/NotesScreen";
import { askToLeave } from "./lib/unsaved";
import { applyDataChanged } from "./store/live";
import type { DataChanged } from "./bindings/DataChanged";
import { InboxScreen, ParkingScreen } from "./screens/TriageScreens";
import { TodayScreen } from "./screens/TodayScreen";
import { CalendarScreen } from "./screens/CalendarScreen";
import { ReportsScreen } from "./screens/ReportsScreen";
import { SettingsDialog } from "./screens/SettingsScreen";
import { TicketScreen } from "./screens/TicketScreen";
import { WelcomeScreen } from "./screens/WelcomeScreen";
import { useNav, type Route } from "./store/nav";
import { useApplyTheme } from "./lib/theme";
import { isNarrow, useNarrow } from "./lib/layout";
import { defOf, eventCombo, resolve, useKeys } from "./lib/shortcuts";
import type { Settings } from "./bindings/Settings";
import { keys, queryClient, useSettings } from "./store/queries";
import { useUi } from "./store/ui";

function Screen({ route }: { route: Route }) {
  switch (route.name) {
    case "today":
      return <TodayScreen />;
    case "board":
      return <BoardScreen />;
    case "list":
      return <ListScreen key={route.due ?? ""} due={route.due} />;
    case "inbox":
      return <InboxScreen />;
    case "parking":
      return <ParkingScreen />;
    case "history":
      return <HistoryScreen />;
    case "notes":
      return <NotesScreen />;
    case "calendar":
      return <CalendarScreen />;
    case "reports":
      return <ReportsScreen />;
    case "project":
      switch (route.view) {
        case "overview":
          return <ProjectOverviewScreen key={route.id} id={route.id} />;
        case "epics":
          return route.epicId ? (
            <EpicScreen key={`${route.id}:${route.epicId}`} id={route.id} epicId={route.epicId} />
          ) : (
            <EpicsScreen key={route.id} id={route.id} />
          );
        case "releases":
          return route.releaseId ? (
            <ReleaseScreen key={`${route.id}:${route.releaseId}`} id={route.id} releaseId={route.releaseId} />
          ) : (
            <ReleasesScreen key={route.id} id={route.id} />
          );
        case "board":
          return <BoardScreen key={route.id} projectId={route.id} />;
        case "calendar":
          return <CalendarScreen key={route.id} projectId={route.id} />;
        case "reports":
          return <ReportsScreen key={route.id} projectId={route.id} />;
        default:
          return (
            <ListScreen
              key={`${route.id}:${route.epicId ?? ""}:${route.due ?? ""}`}
              projectId={route.id}
              epicId={route.epicId}
              due={route.due}
            />
          );
      }
    case "ticket":
      return <TicketScreen key={route.id} id={route.id} />;
  }
}

/** True when the key press is going into a text field. */
function typing(e: KeyboardEvent): boolean {
  const el = e.target as HTMLElement | null;
  return !!el && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName));
}

/** The editor's own Ctrl Shift keys (quote, lists): left to the editor. */
const EDITOR_KEYS = new Set(["Ctrl+Shift+B", "Ctrl+Shift+7", "Ctrl+Shift+8", "Ctrl+Shift+9"]);

const GO: Record<string, Route> = {
  "go.today": { name: "today" },
  "go.board": { name: "board" },
  "go.inbox": { name: "inbox" },
  "go.parking": { name: "parking" },
  "go.list": { name: "list" },
  "go.overdue": { name: "list", due: "overdue" },
  "go.week": { name: "list", due: "week" },
  "go.calendar": { name: "calendar" },
  "go.reports": { name: "reports" },
};

/** What each app-wide shortcut does (keys from lib/shortcuts, which you can change). */
const ACTIONS: Record<string, () => void> = {
  palette: () => {
    const ui = useUi.getState();
    if (ui.paletteOpen) ui.closePalette();
    else ui.openPalette();
  },
  toInbox: () => useUi.getState().openPalette("capture"),
  exportWorkspace: () => {
    useUi.getState().openSettings("backup");
    useUi.getState().requestTransfer("export");
  },
  importWorkspace: () => {
    useUi.getState().openSettings("backup");
    useUi.getState().requestTransfer("import");
  },
  settings: () => useUi.getState().openSettings("general"),
  backup: () => useUi.getState().openSettings("backup"),
  agents: () => useUi.getState().openSettings("agents"),
  account: () => useUi.getState().setAccountOpen(!useUi.getState().accountOpen),
  newTask: () => {
    const r = useNav.getState().route;
    useUi.getState().openNewTicket(r.name === "project" ? { projectId: r.id } : undefined);
  },
  back: () => useNav.getState().back(),
  shortcuts: () => useUi.getState().openShortcuts(),
  menu: () => {
    const ui = useUi.getState();
    if (isNarrow()) ui.setDrawerOpen(!ui.drawerOpen);
    else ui.setSidebarPinned(!ui.sidebarPinned);
  },
  ...Object.fromEntries(Object.entries(GO).map(([id, r]) => [id, () => useNav.getState().go(r)])),
};

function useGlobalShortcuts() {
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      const combo = eventCombo(e);
      if (!combo) return;
      if (useKeys.getState().recording) return;
      const keys = useKeys.getState().keys;
      const id = Object.keys(ACTIONS).find((a) => keys[a] === combo);
      if (!id) return;
      const def = defOf(id);
      // Single keys and Alt keys wait while you type; Ctrl keys don't,
      // except the editor's own.
      if (typing(e) && (!def?.needsModifier || ((e.target as HTMLElement).isContentEditable && EDITOR_KEYS.has(combo)))) return;
      e.preventDefault();
      ACTIONS[id]();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

/** Keeps the shortcut keys in step with settings. */
function useShortcutSettings(settings: Settings | undefined) {
  useEffect(() => {
    useKeys.getState().set(resolve(settings));
  }, [settings]);
}

/** Writes made elsewhere (quick capture, agents using ntscli-task) ask the main window to refresh. */
function useDataChangedEvents() {
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    try {
      const subs = [
        // Changes from anywhere (this app, agents, the ntscli-task CLI), polled by the backend.
        listen<DataChanged | null>("data-changed", (e) => applyDataChanged(e.payload)),
        // A note window changed a note: refresh the Notes panel and its count.
        listen("notes-changed", () => void queryClient.invalidateQueries({ queryKey: keys.notes })),
        // Sync found a device, paired or finished a round.
        listen("sync-changed", () => void queryClient.invalidateQueries({ queryKey: keys.sync })),
        // The New note shortcut or the tray's New note: the Notes panel, with the new
        // note ready to type in (none when all five are used).
        listen<string | null>("open-notes", (e) => {
          useNav.getState().go({ name: "notes" });
          if (e.payload) focusNote(e.payload);
        }),
        // Closing the app with unsaved ticket edits: ask first.
        listen("close-requested", () =>
          void askToLeave().then((ok) => {
            if (ok) void api.quitApp();
          }),
        ),
      ];
      Promise.all(subs)
        .then((us) => {
          const all = () => us.forEach((u) => u());
          if (cancelled) all();
          else unlisten = all;
        })
        .catch(() => {});
    } catch {
      // Not running inside Tauri (tests).
    }
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
}

export default function App() {
  const route = useNav((s) => s.route);
  const drawerOpen = useUi((s) => s.drawerOpen);
  const pinned = useUi((s) => s.sidebarPinned);
  const narrow = useNarrow();
  // Picking a place, or widening the window, closes the drawer.
  useEffect(() => {
    useUi.getState().setDrawerOpen(false);
  }, [route, narrow]);
  useGlobalShortcuts();
  useDataChangedEvents();
  const settings = useSettings().data;
  useShortcutSettings(settings);
  useApplyTheme(settings?.theme);
  if (settings && !settings.onboarded) {
    return (
      <>
        <WelcomeScreen settings={settings} />
        <Toasts />
      </>
    );
  }
  return (
    <div className={`app${pinned ? " sidebar-pinned" : ""}${drawerOpen && narrow ? " drawer-open" : ""}`}>
      <a className="skip-link" href="#main">
        Skip to content
      </a>
      <Sidebar />
      {drawerOpen && narrow && (
        <div className="drawer-backdrop" aria-hidden="true" onClick={() => useUi.getState().setDrawerOpen(false)} />
      )}
      <div className="main-col">
        <TopBar />
        <main className="scroll" id="main" tabIndex={-1}>
          <Screen route={route} />
        </main>
        <Toasts />
      </div>
      <CommandPalette />
      <NewTicketDialog />
      <ProjectDialog />
      <SettingsDialog />
      <ShortcutsDialog />
      <LabelManagerHost />
      <ConfirmHost />
      <PromptHost />
    </div>
  );
}
