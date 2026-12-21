import { QueryCache, QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { TicketFilter } from "../bindings/TicketFilter";
import { clearLoadError, toastError, toastLoadError } from "./toast";

const failing = () => queryClient.getQueryCache().findAll({ predicate: (q) => q.state.status === "error" && q.getObserversCount() > 0 });
const retryFailed = () => {
  for (const q of failing()) if (q.state.fetchStatus === "idle") void q.fetch().catch(() => {});
};

export const queryClient: QueryClient = new QueryClient({
  // A failed load is shown, never mistaken for an empty workspace.
  queryCache: new QueryCache({
    onError: (e) => toastLoadError(e, retryFailed),
    // A load that works means the backend is back: reload what failed before.
    onSuccess: () => (failing().length ? retryFailed() : clearLoadError()),
  }),
  defaultOptions: {
    // Data is local: no background refetching, no retries on errors.
    queries: { staleTime: Infinity, retry: false, refetchOnWindowFocus: false },
    mutations: { onError: toastError },
  },
});

export const keys = {
  settings: ["settings"] as const,
  appInfo: ["appInfo"] as const,
  projects: ["projects"] as const,
  counts: ["counts"] as const,
  labels: ["labels"] as const,
  epics: (projectId: string) => ["epics", projectId] as const,
  epicStats: (projectId: string) => ["epicStats", projectId] as const,
  overview: (projectId: string) => ["overview", projectId] as const,
  releases: (projectId: string) => ["releases", projectId] as const,
  boardColumns: (projectId: string) => ["boardColumns", projectId] as const,
  profilePicture: ["profilePicture"] as const,
  history: ["history"] as const,
  notes: ["notes"] as const,
  tickets: (filter: TicketFilter) => ["tickets", filter] as const,
  ticket: (id: string) => ["ticket", id] as const,
  today: ["today"] as const,
  calendar: (from: string, to: string, projectId: string | null) => ["calendar", from, to, projectId] as const,
  report: (weeks: number, projectId: string | null) => ["report", weeks, projectId] as const,
  sync: ["sync"] as const,
};

/** Data is local and small: after any write, refresh everything that shows tickets. */
export function invalidateData(qc: QueryClient = queryClient) {
  for (const k of ["projects", "counts", "tickets", "ticket", "today", "activity", "labels", "epics", "epicStats", "overview", "releases", "history", "notes", "search", "boardColumns", "calendar", "report"]) {
    void qc.invalidateQueries({ queryKey: [k] });
  }
}

export function useSettings() {
  return useQuery({ queryKey: keys.settings, queryFn: api.getSettings });
}

/** Sync status; refreshed by the `sync-changed` event, and every few seconds while shown. */
export function useSyncStatus() {
  return useQuery({ queryKey: keys.sync, queryFn: api.syncStatus, refetchInterval: 5000 });
}

export function useAppInfo() {
  return useQuery({ queryKey: keys.appInfo, queryFn: api.appInfo });
}

export function useUpdateSettings() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (patch: SettingsPatch) => api.updateSettings(patch),
    onSuccess: (settings) => {
      qc.setQueryData(keys.settings, settings);
      void qc.invalidateQueries({ queryKey: keys.appInfo });
      invalidateData(qc);
    },
  });
}

export function useProjects() {
  return useQuery({ queryKey: keys.projects, queryFn: api.listProjects });
}

export function useCounts() {
  return useQuery({ queryKey: keys.counts, queryFn: api.counts });
}

/** Labels of one project, or of every project. */
export function useLabels(projectId?: string) {
  return useQuery({ queryKey: [...keys.labels, projectId ?? "all"], queryFn: () => api.listLabels(projectId) });
}

/** A project's labels with ticket counts, for the label manager. */
export function useProjectLabels(projectId: string) {
  return useQuery({ queryKey: [...keys.labels, "counts", projectId], queryFn: () => api.projectLabels(projectId) });
}

export function useEpics(projectId: string | undefined) {
  return useQuery({
    queryKey: keys.epics(projectId ?? ""),
    queryFn: () => api.listEpics(projectId ?? ""),
    enabled: !!projectId,
  });
}

export function useEpicStats(projectId: string) {
  return useQuery({ queryKey: keys.epicStats(projectId), queryFn: () => api.listEpicsWithStats(projectId) });
}

export function useProjectOverview(projectId: string) {
  return useQuery({ queryKey: keys.overview(projectId), queryFn: () => api.projectOverview(projectId) });
}

export function useReleases(projectId: string | undefined) {
  return useQuery({
    queryKey: keys.releases(projectId ?? ""),
    queryFn: () => api.listReleases(projectId ?? ""),
    enabled: !!projectId,
  });
}

/** A project's board columns; the all-projects board has none of its own. */
export function useBoardColumns(projectId: string | undefined) {
  return useQuery({
    queryKey: keys.boardColumns(projectId ?? ""),
    queryFn: () => api.listBoardColumns(projectId ?? ""),
    enabled: !!projectId,
  });
}

export function useProfilePicture() {
  return useQuery({ queryKey: keys.profilePicture, queryFn: api.getProfilePicture });
}

export function useNotes() {
  return useQuery({ queryKey: keys.notes, queryFn: api.listNotes });
}

export function useHistory() {
  return useQuery({ queryKey: keys.history, queryFn: () => api.listHistory() });
}

export function useTickets(filter: TicketFilter, enabled = true) {
  return useQuery({ queryKey: keys.tickets(filter), queryFn: () => api.listTickets(filter), enabled });
}

export function useBackups() {
  return useQuery({ queryKey: ["backups"], queryFn: api.listBackups });
}

export function useStorage() {
  return useQuery({ queryKey: ["backups", "storage"], queryFn: api.storageInfo });
}

export function useCalendar(from: string, to: string, projectId: string | null) {
  return useQuery({
    queryKey: keys.calendar(from, to, projectId),
    queryFn: () => api.calendar(from, to, projectId),
    placeholderData: (prev) => prev,
  });
}

export function useReport(weeks: number, projectId: string | null) {
  return useQuery({
    queryKey: keys.report(weeks, projectId),
    queryFn: () => api.report(weeks, projectId),
    placeholderData: (prev) => prev,
  });
}

export function useToday() {
  return useQuery({ queryKey: keys.today, queryFn: api.getToday });
}

export function useRecentActivity(limit = 50, agentsOnly = false) {
  return useQuery({
    queryKey: ["activity", "recent", limit, agentsOnly],
    queryFn: () => api.recentActivity(limit, agentsOnly),
  });
}

export function useTicket(id: string) {
  return useQuery({ queryKey: keys.ticket(id), queryFn: () => api.getTicket(id) });
}

/** A mutation that refreshes all ticket data afterwards. */
export function useDataMutation<A, R>(fn: (args: A) => Promise<R>, opts?: { silentErrors?: boolean }) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSuccess: () => invalidateData(qc),
    ...(opts?.silentErrors ? { onError: () => {} } : {}),
  });
}

// The browser tests (tests/faults.mjs) reset cached data to make screens
// load again. Dev server only: production builds drop this.
if (import.meta.env.DEV && typeof window !== "undefined") {
  (window as unknown as { __queryClient?: typeof queryClient }).__queryClient = queryClient;
}
