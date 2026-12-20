// Project pages: the sidebar's project row, the Overview and the Epics page.
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EpicWithStats } from "../bindings/EpicWithStats";
import type { ProjectOverview } from "../bindings/ProjectOverview";
import type { ReleaseWithStats } from "../bindings/ReleaseWithStats";
import { fakeBackend, project, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { Sidebar } = await import("../components/Sidebar");
const { ProjectOverviewScreen, EpicsScreen, EpicScreen, ReleasesScreen, ReleaseDetail } = await import(
  "../screens/ProjectScreens"
);
const { HistoryScreen } = await import("../screens/HistoryScreen");
const { useNav } = await import("../store/nav");
const { useUi } = await import("../store/ui");
const { queryClient } = await import("../store/queries");

function renderWith(node: React.ReactNode) {
  return render(<QueryClientProvider client={queryClient}>{node}</QueryClientProvider>);
}

const epic = (over: Partial<EpicWithStats["epic"]> = {}, stats: Partial<EpicWithStats> = {}): EpicWithStats => ({
  epic: { id: "e1", project_id: "p1", title: "Search", color: "#0F6E62", description: "", status: "active", ...over },
  total: 4,
  done: 1,
  blocked: 0,
  minutes_left: 180,
  ...stats,
});

const overview = (over: Partial<ProjectOverview> = {}): ProjectOverview => ({
  in_progress: 1,
  global_in_progress: 2,
  wip_limit: 3,
  ready: 4,
  overdue: 0,
  due_this_week: 0,
  ready_minutes: 240,
  blocked: 0,
  blocked_example: null,
  done_this_week: 5,
  next_action: ticket({ id: "n1", key: "PG-7", title: "Wire the search box" }),
  epics: [epic()],
  next_release: null,
  activity: [],
  ...over,
});

describe("project pages", () => {
  afterEach(() => cleanup());
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
    localStorage.clear();
    useUi.setState({ openProjectId: null });
    useNav.setState({ route: { name: "today" } });
  });

  it("opens the Overview from the project name and toggles links with the chevron", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({}));
    renderWith(<Sidebar />);
    await user.click(await screen.findByRole("button", { name: /^Panelglass/ }));
    expect(useNav.getState().route).toEqual({ name: "project", id: "p1", view: "overview" });
    expect(screen.getByRole("button", { name: /Backlog/ })).toBeTruthy();
    const chevron = screen.getByRole("button", { name: "Hide Panelglass links" });
    expect(chevron.getAttribute("aria-expanded")).toBe("true");
    await user.click(chevron);
    expect(screen.queryByRole("button", { name: /Backlog/ })).toBeNull();
    expect(useNav.getState().route).toEqual({ name: "project", id: "p1", view: "overview" });
  });

  it("keeps only one project open in the sidebar", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({ list_projects: () => [project(), project({ id: "p2", key: "MM", name: "Memora" })] }),
    );
    renderWith(<Sidebar />);
    await user.click(await screen.findByRole("button", { name: "Show Panelglass links" }));
    await user.click(screen.getByRole("button", { name: "Show Memora links" }));
    expect(screen.getByRole("button", { name: "Show Panelglass links" })).toBeTruthy();
    expect(screen.getAllByRole("button", { name: /Backlog/ })).toHaveLength(1);
  });

  it("shows the next action on the Overview and adds it to Today", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({ project_overview: () => overview(), plan_add: () => null }),
    );
    renderWith(<ProjectOverviewScreen id="p1" />);
    const card = await screen.findByRole("region", { name: "Next action" });
    expect(within(card).getByText("Wire the search box")).toBeTruthy();
    expect(screen.getByText("Done this week").nextElementSibling?.textContent).toBe("5");
    await user.click(within(card).getByRole("button", { name: "Add to Today" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("plan_add", { ticketId: "n1" }));
  });

  it("lists epics by status with progress and opens an epic's page", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({
        list_epics_with_stats: () => [
          epic({}, { blocked: 1 }),
          epic({ id: "e2", title: "Onboarding", status: "done" }, { total: 3, done: 3, minutes_left: 0 }),
        ],
      }),
    );
    renderWith(<EpicsScreen id="p1" />);
    const card = await screen.findByRole("article", { name: "Search" });
    expect(within(card).getByText("1 of 4 tasks done")).toBeTruthy();
    expect(within(card).getByText("At risk")).toBeTruthy();
    expect(screen.queryByRole("article", { name: "Onboarding" })).toBeNull();
    await user.click(within(card).getByRole("button", { name: "Open" }));
    expect(useNav.getState().route).toEqual({ name: "project", id: "p1", view: "epics", epicId: "e1" });
    await user.click(screen.getByRole("button", { name: /Done 1/ }));
    expect(screen.getByRole("article", { name: "Onboarding" })).toBeTruthy();
  });

  it("groups an epic's tasks by stage and adds tasks to it", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({
        list_epics_with_stats: () => [epic({ description: "Find anything fast" })],
        list_tickets: (a) => {
          const f = (a as { filter: { epic_ids?: string[]; archived?: boolean } }).filter;
          if (f.epic_ids) {
            return f.archived
              ? [ticket({ id: "old", key: "PG-9", title: "Old work", status: "done", epic_id: "e1", archived_at: 1 })]
              : [
                  ticket({ id: "a", key: "PG-1", title: "Index titles", status: "in_progress", epic_id: "e1" }),
                  ticket({ id: "b", key: "PG-2", title: "Ranking", status: "backlog", epic_id: "e1" }),
                ];
          }
          return [ticket({ id: "a", epic_id: "e1" }), ticket({ id: "x", key: "PG-5", title: "Loose task" })];
        },
        update_ticket: () => ticket(),
      }),
    );
    renderWith(<EpicScreen id="p1" epicId="e1" />);
    expect(await screen.findByRole("heading", { name: "Search", level: 1 })).toBeTruthy();
    expect(screen.getByText("Find anything fast")).toBeTruthy();
    const progress = await screen.findByRole("region", { name: /^In progress/ });
    expect(within(progress).getByText("Index titles")).toBeTruthy();
    expect(within(await screen.findByRole("region", { name: /^Done/ })).getByText("Old work")).toBeTruthy();
    await user.selectOptions(screen.getByLabelText("Add a task to this epic"), "x");
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_ticket", { id: "x", patch: { epic_id: "e1" } }));
    await user.click(screen.getByRole("button", { name: "New task" }));
    expect(useUi.getState().newTicket).toEqual({ projectId: "p1", epicId: "e1" });
    useUi.setState({ newTicket: null });
  });

  const release = (over: Partial<ReleaseWithStats["release"]> = {}): ReleaseWithStats => ({
    release: {
      id: "r1",
      project_id: "p1",
      name: "1.2",
      status: "in_progress",
      due_date: null,
      notes: "",
      checklist: [{ text: "Release notes written", done: false }],
      shipped_at: null,
      created_at: 0,
      ...over,
    },
    total: 1,
    done: 0,
    blocked: 0,
    minutes_left: 60,
  });

  it("shows releases as cards by status and opens one on its own page", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({
        list_releases: () => [release(), release({ id: "r0", name: "1.1", status: "shipped", shipped_at: 1 })],
      }),
    );
    renderWith(<ReleasesScreen id="p1" />);
    const card = await screen.findByRole("button", { name: /^1\.2, In progress/ });
    expect(screen.queryByRole("button", { name: /^1\.1,/ })).toBeNull();
    await user.click(card);
    expect(useNav.getState().route).toEqual({ name: "project", id: "p1", view: "releases", releaseId: "r1" });
    await user.click(screen.getByRole("button", { name: /Shipped 1/ }));
    expect(screen.getByRole("button", { name: /^1\.1, Shipped/ })).toBeTruthy();
  });

  it("shows a release's tasks and checklist and adds a task to it", async () => {
    const user = userEvent.setup();
    const rel = release();
    const opened: string[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: (a) => {
          const f = (a as { filter: { release_ids?: string[]; archived?: boolean } }).filter;
          if (f.release_ids) return f.archived ? [] : [ticket({ id: "in", key: "PG-1", title: "In it", release_id: "r1" })];
          return [ticket({ id: "in", key: "PG-1", release_id: "r1" }), ticket({ id: "out", key: "PG-2", title: "Not yet" })];
        },
        update_ticket: () => ticket(),
        update_release: () => rel.release,
      }),
    );
    renderWith(<ReleaseDetail r={rel} projectId="p1" openTicket={(id) => opened.push(id)} onDeleted={() => {}} />);
    const detail = await screen.findByRole("region", { name: "1.2" });
    await user.click(await within(detail).findByText("In it"));
    expect(opened).toEqual(["in"]);
    await user.selectOptions(within(detail).getByLabelText("Add a task"), "out");
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_ticket", { id: "out", patch: { release_id: "r1" } }));
    await user.click(within(detail).getByRole("checkbox", { name: "Release notes written" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("update_release", {
        id: "r1",
        patch: { checklist: [{ text: "Release notes written", done: true }] },
      }),
    );
  });

  it("groups a release's tasks by stage, flags blocked ones, and moves the release to its next status", async () => {
    const user = userEvent.setup();
    const rel = release({ status: "planned" });
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: (a) => {
          const f = (a as { filter: { release_ids?: string[]; archived?: boolean } }).filter;
          if (!f.release_ids || f.archived) return [];
          return [
            ticket({ id: "a", key: "PG-1", title: "Doing", status: "in_progress", release_id: "r1" }),
            ticket({ id: "b", key: "PG-2", title: "Stuck", status: "backlog", blocked: true, release_id: "r1" }),
          ];
        },
        update_release: () => rel.release,
      }),
    );
    renderWith(<ReleaseDetail r={rel} projectId="p1" openTicket={() => {}} onDeleted={() => {}} />);
    const doing = await screen.findByRole("group", { name: /^In progress/ });
    expect(within(doing).getByText("Doing")).toBeTruthy();
    const backlog = screen.getByRole("group", { name: /^Backlog/ });
    expect(within(backlog).getByText("Blocked")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Start release" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("update_release", { id: "r1", patch: { status: "in_progress" } }),
    );
    await user.click(screen.getByRole("button", { name: "New task" }));
    expect(useUi.getState().newTicket).toEqual({ projectId: "p1", releaseId: "r1" });
    useUi.setState({ newTicket: null });
  });
  it("groups History by week with reasons, and reopens a task", async () => {
    const user = userEvent.setup();
    const mon = new Date(2026, 10, 30, 12).getTime();
    invoke.mockImplementation(
      fakeBackend({
        list_history: () => [
          ticket({ id: "a", key: "PG-3", title: "Shipped thing", status: "done", done_at: mon + 86_400_000, archived_at: 1 }),
          ticket({ id: "b", key: "PG-4", title: "Dropped thing", status: "cancelled", done_at: mon, cancel_reason: "Duplicate", archived_at: 1 }),
          ticket({ id: "c", key: "PG-5", title: "Older", status: "done", done_at: mon - 7 * 86_400_000, archived_at: 1 }),
        ],
        reopen_ticket: () => ticket({ id: "b" }),
      }),
    );
    renderWith(<HistoryScreen />);
    expect(await screen.findByText("1 done, 1 cancelled")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "Export week" })).toHaveLength(2);
    expect(screen.getByText("Duplicate")).toBeTruthy();
    const row = screen.getByText("Dropped thing").closest("li") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Reopen" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("reopen_ticket", { id: "b" }));
  });
});
