// Test helpers: a fake Tauri backend for UI tests.
import type { ProjectWithStats } from "../bindings/ProjectWithStats";
import type { Settings } from "../bindings/Settings";
import type { TicketSummary } from "../bindings/TicketSummary";
import type { TodayView } from "../bindings/TodayView";

export const settings: Settings = {
  display_name: "John",
  onboarded: true,
  theme: "light",
  wip_limit: 3,
  active_project_cap: 3,
  daily_capacity_minutes: 300,
  today_focus_max: 3,
  minimize_to_tray: true,
  quick_capture_shortcut: "Ctrl+Alt+Space", note_shortcut: "Ctrl+Alt+N", shortcuts: {},
  quick_capture_project_id: null,
  agents_can_change: true,
  backup_dir: null,
  backup_interval_hours: 24,
  backup_retention: 10,
  backup_include_attachments: true,
  keep_original_images: false,
};

export function project(over: Partial<ProjectWithStats["project"]> = {}): ProjectWithStats {
  return {
    project: {
      id: "p1",
      key: "PG",
      name: "Panelglass",
      color: "#4B4FD8",
      description: "",
      status: "active",
      next_number: 10,
      created_at: 0,
      updated_at: 0,
      ...over,
    },
    open_count: 3,
    overdue_count: 0,
    blocked_count: 0,
    inbox_count: 0,
    parked_count: 0,
    days_since_activity: 0,
    health: "good",
    health_reason: "On track",
  };
}

export function ticket(over: Partial<TicketSummary> = {}): TicketSummary {
  return {
    id: "t1",
    key: "PG-1",
    number: 1,
    project_id: "p1",
    project_key: "PG",
    project_name: "Panelglass",
    project_color: "#4B4FD8",
    project_status: "active",
    title: "A ticket",
    status: "todo",
    priority: "medium",
    type: "task",
    estimate_minutes: 60,
    due_date: null,
    epic_id: null,
    release_id: null,
    parked: false,
    blocked: false,
    position: 1024,
    labels: [],
    created_at: 0,
    updated_at: 0,
    done_at: null,
    cancel_reason: null,
    archived_at: null,
    board_column_id: null,
    board_column: null,
    ...over,
  };
}

export function todayView(over: Partial<TodayView> = {}): TodayView {
  return {
    date: "2026-12-06",
    focus: [],
    focus_max: 3,
    overdue_count: 0,
    due_week_count: 0,
    planned_minutes: 0,
    capacity_minutes: 300,
    done_today: 0,
    in_progress: 0,
    wip_limit: 3,
    active_projects: 1,
    active_project_cap: 3,
    due: [],
    suggestions: [],
    next_actions: [],
    inbox: [],
    inbox_count: 0,
    agent_activity: [],
    ...over,
  };
}

type Handler = (args: Record<string, unknown>) => unknown;

/** Builds an invoke() fake from per-command handlers, with defaults for the shell. */
export function fakeBackend(handlers: Record<string, Handler>) {
  const defaults: Record<string, Handler> = {
    get_settings: () => settings,
    app_info: () => ({
      name: "NexTaskSpace",
      version: "0.1.0",
      schema_version: 1,
      device_id: "dev",
      data_dir: "C:\\data",
      log_dir: "C:\\logs",
      sync_backend: "none",
      global_shortcuts: true,
    }),
    list_projects: () => [project()],
    counts: () => ({ inbox: 0, parked: 0, in_progress: 0, active_projects: 1 }),
    list_labels: () => [],
    list_tickets: () => [],
    list_epics: () => [],
    list_releases: () => [],
    list_history: () => [],
    list_notes: () => [],
    search_tickets: () => [],
    get_today: () => todayView(),
    list_board_columns: () => ({ stage_names: {}, columns: [] }),
    get_profile_picture: () => null,
    sync_status: () => ({ enabled: false, device_name: "THIS-PC", devices: [], nearby: [], pairing: null, paired_with: null, last: null, error: null }),
  };
  return async (cmd: string, args?: Record<string, unknown>) => {
    const h = handlers[cmd] ?? defaults[cmd];
    if (!h) throw { code: "not_found", message: `unknown command ${cmd}` };
    return h(args ?? {});
  };
}
