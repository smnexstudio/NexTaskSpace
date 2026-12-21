import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CalendarView } from "../bindings/CalendarView";
import type { ReportView } from "../bindings/ReportView";
import { fakeBackend, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { CalendarScreen } = await import("../screens/CalendarScreen");
const { ReportsScreen } = await import("../screens/ReportsScreen");
const { queryClient } = await import("../store/queries");
const { addDays, mondayOf, monthDays, weekDays, weekTitle } = await import("../lib/dates");
const { isoDate } = await import("../lib/format");

const today = isoDate();

function calendarView(over: Partial<CalendarView> = {}): CalendarView {
  return {
    from: "",
    to: "",
    today,
    due: [],
    done: [],
    overdue: [],
    no_date: [],
    no_date_count: 0,
    releases: [],
    plan_days: [],
    capacity_minutes: 300,
    ...over,
  };
}

function show(ui: React.ReactNode) {
  return render(<QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>);
}

/** A DataTransfer good enough for drag and drop in jsdom. */
function dataTransfer() {
  const data: Record<string, string> = {};
  return {
    data,
    effectAllowed: "",
    dropEffect: "",
    get types() {
      return Object.keys(data);
    },
    setData: (k: string, v: string) => (data[k] = v),
    getData: (k: string) => data[k] ?? "",
  };
}

describe("dates", () => {
  it("builds whole Monday-to-Sunday weeks", () => {
    const days = monthDays("2026-12-20");
    expect(days[0]).toBe("2026-11-30");
    expect(days[days.length - 1]).toBe("2027-01-03");
    expect(days.length % 7).toBe(0);
    expect(weekDays("2026-12-20")).toEqual(["2026-12-14", "2026-12-15", "2026-12-16", "2026-12-17", "2026-12-18", "2026-12-19", "2026-12-20"]);
    expect(mondayOf("2026-12-21")).toBe("2026-12-21");
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(weekTitle("2026-12-31")).toContain("2027");
  });
});

describe("calendar", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
    localStorage.clear();
  });

  it("puts tasks, releases and plans on their days, and moves overdue tasks to today", async () => {
    const user = userEvent.setup();
    const soon = ticket({ id: "a", key: "PG-1", title: "Pricing page layout", due_date: today, priority: "high" });
    const late = ticket({ id: "b", key: "PG-2", title: "Cookie banner copy", due_date: addDays(today, -2) });
    const updates: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        calendar: () =>
          calendarView({
            due: [soon, late],
            overdue: [late],
            releases: [
              {
                id: "r",
                project_id: "p1",
                project_key: "PG",
                project_color: "#4B4FD8",
                name: "2.4",
                status: "planned",
                date: today,
                shipped: false,
              },
            ],
            plan_days: [{ date: today, planned: 4, done: 3 }],
          }),
        update_ticket: (a) => {
          updates.push(a);
          return soon;
        },
      }),
    );
    show(<CalendarScreen />);
    expect(await screen.findByRole("button", { name: "PG-1 Pricing page layout" })).toBeTruthy();
    expect(screen.getByRole("img", { name: "High priority" })).toBeTruthy();
    expect(screen.getAllByTitle("PG 2.4 due").length).toBeGreaterThan(0);
    expect(screen.getByText("3 of 4 planned tasks done that day")).toBeTruthy();
    const banner = screen.getByRole("status");
    expect(within(banner).getByText("1 overdue")).toBeTruthy();
    await user.click(within(banner).getByRole("button", { name: "Move to today" }));
    await waitFor(() => expect(updates).toEqual([{ id: "b", patch: { due_date: today } }]));
  });

  it("changes a due date by dragging a task to another day, and clears it on the panel", async () => {
    const t = ticket({ id: "a", key: "PG-1", title: "Lazy-load images", due_date: today });
    const updates: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        calendar: () => calendarView({ due: [t] }),
        update_ticket: (a) => {
          updates.push(a);
          return t;
        },
      }),
    );
    show(<CalendarScreen />);
    const chip = await screen.findByRole("button", { name: "PG-1 Lazy-load images" });
    const target = addDays(today, 1) <= monthDays(today).slice(-1)[0] ? addDays(today, 1) : addDays(today, -1);
    const cell = document.querySelector(`[role="gridcell"][aria-label="${new Date(`${target}T00:00:00`).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric" })}"]`)!;
    const dt = dataTransfer();
    fireEvent.dragStart(chip, { dataTransfer: dt });
    fireEvent.dragOver(cell, { dataTransfer: dt });
    expect(cell.className).toContain("drop");
    fireEvent.drop(cell, { dataTransfer: dt });
    await waitFor(() => expect(updates).toEqual([{ id: "a", patch: { due_date: target } }]));

    const panel = screen.getByRole("complementary", { name: "No due date" });
    fireEvent.dragStart(chip, { dataTransfer: dt });
    fireEvent.drop(panel, { dataTransfer: dt });
    await waitFor(() => expect(updates).toHaveLength(2));
    expect(updates[1]).toEqual({ id: "a", patch: { due_date: null } });
  });

  it("hides and shows the No due date panel, and remembers it", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({
        calendar: () => calendarView({ no_date: [ticket({ id: "n", key: "PG-9", title: "Label cables" })], no_date_count: 1 }),
      }),
    );
    show(<CalendarScreen />);
    expect(await screen.findByRole("button", { name: "PG-9 Label cables" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Hide the No due date panel" }));
    expect(screen.queryByRole("button", { name: "PG-9 Label cables" })).toBeNull();
    expect(localStorage.getItem("nts.calendarNoDate")).toBe("closed");
    await user.click(screen.getByRole("button", { name: /Show the No due date panel/ }));
    expect(screen.getByRole("button", { name: "PG-9 Label cables" })).toBeTruthy();
  });

  it("week view shows each day's load against capacity", async () => {
    const user = userEvent.setup();
    const big = ticket({ id: "a", key: "PG-1", title: "Big one", due_date: today, estimate_minutes: 400 });
    invoke.mockImplementation(fakeBackend({ calendar: () => calendarView({ due: [big] }) }));
    show(<CalendarScreen />);
    await user.click(await screen.findByRole("button", { name: "Week" }));
    await waitFor(() => expect(screen.getByRole("img", { name: "Due: 6h 40m of 5h, over" })).toBeTruthy());
    expect(screen.getByText(/is over capacity by 1h 40m/)).toBeTruthy();
    expect(localStorage.getItem("nts.calendarView")).toBe("week");
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("calendar", { from: mondayOf(today), to: addDays(mondayOf(today), 6), projectId: null }),
    );
  });
});

function reportView(over: Partial<ReportView> = {}): ReportView {
  const weeks = Array.from({ length: 12 }, (_, i) => ({
    start: addDays(mondayOf(today), -7 * (11 - i)),
    created: 10,
    done: i === 11 ? 14 : 11,
    done_with_due: 4,
    done_on_time: 3,
    planned: 10,
    planned_done: 7,
    open_at_end: 90 + i,
  }));
  return {
    today,
    weeks,
    plan_days: [{ date: today, planned: 4, done: 3 }],
    by_project: [{ id: "p1", name: "Panelglass", color: "#4B4FD8", tasks: 61, minutes: 3480 }],
    by_type: [
      { id: "bug", name: "bug", color: null, tasks: 20, minutes: 600 },
      { id: "task", name: "task", color: null, tasks: 41, minutes: 2880 },
    ],
    by_epic: [{ id: "", name: "No epic", color: null, tasks: 61, minutes: 3480 }],
    open_count: 96,
    parked_count: 5,
    inbox_count: 3,
    old_count: 1,
    old_parked: 0,
    oldest: [ticket({ id: "o", key: "PG-12", title: "Move the blog", created_at: Date.now() - 200 * 86_400_000, status: "backlog" })],
    ...over,
  };
}

describe("reports", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
    localStorage.clear();
  });

  it("shows the tiles, charts and tables, and switches range and grouping", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ report: () => reportView() }));
    show(<ReportsScreen />);
    expect(await screen.findByText("Done this week")).toBeTruthy();
    expect(screen.getByText("3 more than last week")).toBeTruthy();
    expect(screen.getAllByText("75%")).toHaveLength(2);
    expect(screen.getByText("Of 48 done tasks with a due date")).toBeTruthy();
    expect(screen.getByText("96")).toBeTruthy();
    expect(screen.getByRole("img", { name: /Tasks done per week, 12 weeks\. 135 in all\./ })).toBeTruthy();
    expect(screen.getByText("Backlog shrank by 15 tasks")).toBeTruthy();
    expect(screen.getByText(/3 of 4 planned tasks done/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Move the blog" })).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Type" }));
    const where = screen.getByRole("region", { name: "Where the time goes" });
    expect(within(where).getByRole("rowheader", { name: "Bug" })).toBeTruthy();
    expect(within(where).getByRole("rowheader", { name: "Task" })).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Year" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("report", { weeks: 52, projectId: null }));
    expect(localStorage.getItem("nts.reportWeeks")).toBe("52");
  });

  it("counts tasks when nothing done has an estimate", async () => {
    invoke.mockImplementation(
      fakeBackend({
        report: () => reportView({ by_project: [{ id: "p1", name: "Panelglass", color: "#4B4FD8", tasks: 7, minutes: 0 }] }),
      }),
    );
    show(<ReportsScreen />);
    expect(await screen.findByText(/None had an estimate, so this counts tasks/)).toBeTruthy();
  });
});
