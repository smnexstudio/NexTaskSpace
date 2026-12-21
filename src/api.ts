// Typed wrappers around Tauri commands. The frontend never talks to SQLite;
// every read and write goes through these.
import { invoke } from "@tauri-apps/api/core";
import type { ActivityEntry } from "./bindings/ActivityEntry";
import type { TicketEvent } from "./bindings/TicketEvent";
import type { LabelWithCount } from "./bindings/LabelWithCount";
import type { AgentSetup } from "./bindings/AgentSetup";
import type { AppInfo } from "./bindings/AppInfo";
import type { BackupInfo } from "./bindings/BackupInfo";
import type { ExportOptions } from "./bindings/ExportOptions";
import type { ExportPreview } from "./bindings/ExportPreview";
import type { ExportResult } from "./bindings/ExportResult";
import type { ImportMode } from "./bindings/ImportMode";
import type { ImportPlan } from "./bindings/ImportPlan";
import type { RestorePreview } from "./bindings/RestorePreview";
import type { StorageInfo } from "./bindings/StorageInfo";
import type { Attachment } from "./bindings/Attachment";
import type { BoardSetup } from "./bindings/BoardSetup";
import type { CalendarView } from "./bindings/CalendarView";
import type { ReportView } from "./bindings/ReportView";
import type { SaveBoardSetup } from "./bindings/SaveBoardSetup";
import type { Comment } from "./bindings/Comment";
import type { Counts } from "./bindings/Counts";
import type { Epic } from "./bindings/Epic";
import type { ErrorCode } from "./bindings/ErrorCode";
import type { ErrorPayload } from "./bindings/ErrorPayload";
import type { Label } from "./bindings/Label";
import type { MoveTicket } from "./bindings/MoveTicket";
import type { NewProject } from "./bindings/NewProject";
import type { NewTicket } from "./bindings/NewTicket";
import type { EpicPatch } from "./bindings/EpicPatch";
import type { EpicWithStats } from "./bindings/EpicWithStats";
import type { Project } from "./bindings/Project";
import type { ProjectOverview } from "./bindings/ProjectOverview";
import type { NewRelease } from "./bindings/NewRelease";
import type { NewNote } from "./bindings/NewNote";
import type { Note } from "./bindings/Note";
import type { NotePatch } from "./bindings/NotePatch";
import type { Release } from "./bindings/Release";
import type { ReleasePatch } from "./bindings/ReleasePatch";
import type { ReleaseWithStats } from "./bindings/ReleaseWithStats";
import type { ProjectCreated } from "./bindings/ProjectCreated";
import type { ProjectPatch } from "./bindings/ProjectPatch";
import type { ProjectStatus } from "./bindings/ProjectStatus";
import type { ProjectWithStats } from "./bindings/ProjectWithStats";
import type { Settings } from "./bindings/Settings";
import type { SettingsPatch } from "./bindings/SettingsPatch";
import type { TicketFilter } from "./bindings/TicketFilter";
import type { TicketDetail } from "./bindings/TicketDetail";
import type { TicketPatch } from "./bindings/TicketPatch";
import type { TicketSummary } from "./bindings/TicketSummary";
import type { TodayView } from "./bindings/TodayView";
import type { JoinMode } from "./bindings/JoinMode";
import type { SyncStatus } from "./bindings/SyncStatus";

export class ApiError extends Error {
  readonly code: ErrorCode;
  constructor(code: ErrorCode, message: string) {
    super(message);
    this.name = "ApiError";
    this.code = code;
  }
}

function isPayload(e: unknown): e is ErrorPayload {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

export function toApiError(e: unknown): ApiError {
  if (e instanceof ApiError) return e;
  if (isPayload(e)) return new ApiError(e.code, e.message);
  if (e instanceof Error) return new ApiError("internal", e.message);
  return new ApiError("internal", String(e));
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toApiError(e);
  }
}

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  openAppFolder: (which: "data" | "logs") => call<void>("open_app_folder", { which }),
  getSettings: () => call<Settings>("get_settings"),
  updateSettings: (patch: SettingsPatch) => call<Settings>("update_settings", { patch }),

  listProjects: () => call<ProjectWithStats[]>("list_projects"),
  createProject: (input: NewProject) => call<ProjectCreated>("create_project", { input }),
  updateProject: (id: string, patch: ProjectPatch) => call<Project>("update_project", { id, patch }),
  setProjectStatus: (id: string, status: ProjectStatus) => call<Project>("set_project_status", { id, status }),
  deleteProject: (id: string) => call<void>("delete_project", { id }),

  listTickets: (filter: TicketFilter) => call<TicketSummary[]>("list_tickets", { filter }),
  searchTickets: (text: string, limit?: number) => call<TicketSummary[]>("search_tickets", { text, limit }),
  getTicket: (id: string) => call<TicketDetail>("get_ticket", { id }),
  addComment: (ticketId: string, bodyJson: string) => call<Comment>("add_comment", { ticketId, bodyJson }),
  editComment: (id: string, bodyJson: string) => call<Comment>("edit_comment", { id, bodyJson }),
  deleteComment: (id: string) => call<void>("delete_comment", { id }),
  createTicket: (input: NewTicket) => call<TicketSummary>("create_ticket", { input }),
  updateTicket: (id: string, patch: TicketPatch) => call<TicketSummary>("update_ticket", { id, patch }),
  moveTicket: (input: MoveTicket) => call<TicketSummary>("move_ticket", { input }),
  deleteTicket: (id: string) => call<void>("delete_ticket", { id }),
  counts: () => call<Counts>("counts"),

  listLabels: (projectId?: string) => call<Label[]>("list_labels", { projectId }),
  projectLabels: (projectId: string) => call<LabelWithCount[]>("project_labels", { projectId }),
  createLabel: (projectId: string, name: string, color: string) => call<Label>("create_label", { projectId, name, color }),
  updateLabel: (id: string, name?: string, color?: string) => call<Label>("update_label", { id, name, color }),
  deleteLabel: (id: string) => call<void>("delete_label", { id }),
  setTicketLabels: (ticketId: string, labelIds: string[]) =>
    call<TicketSummary>("set_ticket_labels", { ticketId, labelIds }),

  listEpics: (projectId: string) => call<Epic[]>("list_epics", { projectId }),
  createEpic: (projectId: string, title: string, color: string) =>
    call<Epic>("create_epic", { projectId, title, color }),
  updateEpic: (id: string, patch: EpicPatch) => call<Epic>("update_epic", { id, patch }),
  listEpicsWithStats: (projectId: string) => call<EpicWithStats[]>("list_epics_with_stats", { projectId }),
  projectOverview: (projectId: string) => call<ProjectOverview>("project_overview", { projectId }),
  listReleases: (projectId: string) => call<ReleaseWithStats[]>("list_releases", { projectId }),
  createRelease: (input: NewRelease) => call<Release>("create_release", { input }),
  updateRelease: (id: string, patch: ReleasePatch) => call<Release>("update_release", { id, patch }),
  deleteRelease: (id: string) => call<void>("delete_release", { id }),
  listHistory: (projectId?: string) => call<TicketSummary[]>("list_history", { projectId: projectId ?? null }),
  closeWeekNow: () => call<number>("close_week_now"),
  reopenTicket: (id: string) => call<TicketSummary>("reopen_ticket", { id }),
  setUnsaved: (value: boolean) => call<void>("set_unsaved", { value }),
  quitApp: () => call<void>("quit_app"),
  listNotes: () => call<Note[]>("list_notes"),
  getNote: (id: string) => call<Note>("get_note", { id }),
  createNote: (input: NewNote = {}) => call<Note>("create_note", { input }),
  updateNote: (id: string, patch: NotePatch) => call<Note>("update_note", { id, patch }),
  archiveNote: (id: string) => call<Note>("archive_note", { id }),
  restoreNote: (id: string) => call<Note>("restore_note", { id }),
  deleteNote: (id: string) => call<void>("delete_note", { id }),
  showAllNotes: () => call<void>("show_all_notes"),
  hideAllNotes: () => call<void>("hide_all_notes"),
  exportHistoryWeek: (week: string, path: string) => call<void>("export_history_week", { week, path }),
  deleteEpic: (id: string) => call<void>("delete_epic", { id }),

  attachFile: (ticketId: string, path: string) => call<Attachment>("attach_file", { ticketId, path }),
  saveAttachment: (id: string, path: string) => call<void>("save_attachment", { id, path }),
  deleteAttachment: (id: string) => call<void>("delete_attachment", { id }),

  captureTicket: (text: string, projectId?: string | null) =>
    call<TicketSummary>("capture_ticket", { text, projectId: projectId ?? null }),
  openCapture: () => call<void>("open_capture"),
  closeCapture: () => call<void>("close_capture"),

  backupNow: () => call<BackupInfo>("backup_now"),
  listBackups: () => call<BackupInfo[]>("list_backups"),
  previewRestore: (path: string, key: string | null = null) =>
    call<RestorePreview>("preview_restore", { path, key }),
  restoreBackup: (path: string, key: string | null = null) => call<BackupInfo>("restore_backup", { path, key }),
  backupKey: () => call<string>("backup_key"),
  exportData: (options: ExportOptions, path: string) => call<number>("export_data", { options, path }),
  exportPreview: (options: ExportOptions) => call<ExportPreview>("export_preview", { options }),
  exportWorkspace: (path: string, passphrase: string | null = null) =>
    call<ExportResult>("export_workspace", { path, passphrase }),
  workspaceIsLocked: (path: string) => call<boolean>("workspace_is_locked", { path }),
  planImport: (path: string, mode: ImportMode, projectId: string | null, passphrase: string | null = null) =>
    call<ImportPlan>("plan_import", { path, mode, projectId, passphrase }),
  applyImport: (
    path: string,
    mode: ImportMode,
    projectId: string | null,
    confirm: string | null,
    passphrase: string | null = null,
  ) => call<ImportPlan>("apply_import", { path, mode, projectId, confirm, passphrase }),
  storageInfo: () => call<StorageInfo>("storage_info"),
  setBackupDir: (path: string | null) => call<Settings>("set_backup_dir", { path }),
  showInFolder: (path: string) => call<void>("show_in_folder", { path }),

  syncStatus: () => call<SyncStatus>("sync_status"),
  syncSetEnabled: (on: boolean) => call<SyncStatus>("sync_set_enabled", { on }),
  syncStartPairing: () => call<SyncStatus>("sync_start_pairing"),
  syncCancelPairing: () => call<SyncStatus>("sync_cancel_pairing"),
  syncJoin: (deviceId: string, code: string, mode: JoinMode) =>
    call<SyncStatus>("sync_join", { deviceId, code, mode }),
  syncRemoveDevice: (deviceId: string) => call<SyncStatus>("sync_remove_device", { deviceId }),
  syncNow: () => call<SyncStatus>("sync_now"),
  syncJoinAddress: (address: string, code: string, mode: JoinMode) =>
    call<SyncStatus>("sync_join_address", { address, code, mode }),
  syncSetAddress: (deviceId: string, address: string | null) =>
    call<SyncStatus>("sync_set_address", { deviceId, address }),
  syncSetPort: (port: number | null) => call<SyncStatus>("sync_set_port", { port }),
  syncDiagnostics: () => call<string>("sync_diagnostics"),
  syncSetDeviceName: (name: string | null) => call<SyncStatus>("sync_set_device_name", { name }),
  syncRenameDevice: (deviceId: string, name: string | null) =>
    call<SyncStatus>("sync_rename_device", { deviceId, name }),

  undoActivity: (id: string) => call<void>("undo_activity", { id }),
  agentSetups: () => call<AgentSetup[]>("agent_setups"),

  listBoardColumns: (projectId: string) => call<BoardSetup>("list_board_columns", { projectId }),
  saveBoardColumns: (projectId: string, input: SaveBoardSetup) =>
    call<BoardSetup>("save_board_columns", { projectId, input }),
  getProfilePicture: () => call<string | null>("get_profile_picture"),
  setProfilePicture: (dataUrl: string | null) => call<string | null>("set_profile_picture", { dataUrl }),

  calendar: (from: string, to: string, projectId?: string | null) =>
    call<CalendarView>("calendar", { from, to, projectId: projectId ?? null }),
  report: (weeks: number, projectId?: string | null) => call<ReportView>("report", { weeks, projectId: projectId ?? null }),
  getToday: () => call<TodayView>("get_today"),
  planAdd: (ticketId: string) => call<void>("plan_add", { ticketId }),
  planRemove: (ticketId: string) => call<void>("plan_remove", { ticketId }),
  planReorder: (ticketIds: string[]) => call<void>("plan_reorder", { ticketIds }),
  ticketHistory: (ticketId: string) => call<TicketEvent[]>("ticket_history", { ticketId }),
  ticketRevision: (id: string) => call<string | null>("ticket_revision", { id }),
  undoTicketEvent: (id: string) => call<void>("undo_ticket_event", { id }),
  restoreTicketEvent: (id: string) => call<void>("restore_ticket_event", { id }),
  recentActivity: (limit?: number, agentsOnly?: boolean) =>
    call<ActivityEntry[]>("recent_activity", { limit, agentsOnly }),
};
