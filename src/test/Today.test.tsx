import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, project, ticket, todayView } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { TodayScreen } = await import("../screens/TodayScreen");
const { ConfirmHost } = await import("../components/Dialog");
const { queryClient } = await import("../store/queries");
const { useNav } = await import("../store/nav");
const { dueLabel } = await import("../lib/format");

function renderToday() {
  return render(
    <QueryClientProvider client={queryClient}>
      <TodayScreen />
      <ConfirmHost />
    </QueryClientProvider>,
  );
}

const a = ticket({ id: "a", key: "PG-1", title: "Wire bubble detection", status: "in_progress", estimate_minutes: 120 });
const b = ticket({ id: "b", key: "PG-2", title: "Export reader pages", due_date: "2026-12-01" });
const c = ticket({ id: "c", key: "PG-3", title: "Fix crash", estimate_minutes: 240 });

describe("today", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("plans a suggestion into focus and shows stats", async () => {
    const user = userEvent.setup();
    let focus = [a];
    const added: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        get_today: () =>
          todayView({
            focus,
            planned_minutes: focus.reduce((s, t) => s + (t.estimate_minutes ?? 0), 0),
            in_progress: 1,
            due: [b],
            suggestions: [b, c].filter((t) => !focus.includes(t)),
            next_actions: [{ project: project(), ticket: b }],
            inbox: [ticket({ id: "i", title: "Try a translation cache", status: "inbox" })],
            inbox_count: 4,
            agent_activity: [
              {
                id: "x",
                ts: Date.now(),
                actor: "agent:Claude",
                action: "create",
                entity: "ticket",
                entity_id: "a",
                summary: "created PG-1 Wire bubble detection",
                ticket_key: "PG-1",
                can_undo: true,
                undone_at: null,
              },
            ],
          }),
        plan_add: (args) => {
          added.push(args.ticketId);
          focus = [...focus, c];
          return null;
        },
      }),
    );
    renderToday();
    const focusCard = await screen.findByRole("region", { name: "Today's focus" });
    expect(focusCard.textContent).toContain("PG-1");
    // Planned time shows against the daily capacity; Done today has no bar.
    expect(screen.getByRole("progressbar", { name: "Planned time" })).toBeTruthy();
    expect(screen.getByText("/ 5h")).toBeTruthy();
    expect(screen.queryByRole("progressbar", { name: "Done today" })).toBeNull();
    expect(screen.getByText("of 1 planned")).toBeTruthy();
    expect(screen.getByRole("progressbar", { name: "In progress (WIP limit)" })).toBeTruthy();
    expect(screen.queryByText(/over capacity/)).toBeNull();
    expect(screen.getByRole("region", { name: "Overdue and due soon" }).textContent).toContain("5 days overdue");
    // Next action per project, Inbox and Agent activity are not on Today.
    expect(screen.queryByText("4 new")).toBeNull();
    expect(screen.queryByRole("region", { name: "Agent activity" })).toBeNull();
    expect(screen.queryByRole("region", { name: "Next action per project" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "Add PG-3 to focus" }));
    expect(added).toEqual(["c"]);
    await waitFor(() => expect(screen.getByRole("region", { name: "Today's focus" }).textContent).toContain("PG-3"));
    // 2h + 4h is over the 5h capacity: said once, as a chip on the focus card.
    const chip = await screen.findByText("1h over capacity");
    expect(chip.getAttribute("title")).toContain("over your 5h daily capacity");
    expect(screen.queryByText(/Drop a task or trim/, { selector: ".callout" })).toBeNull();
  });

  it("marks a focus task done with the checkbox and removes another", async () => {
    const user = userEvent.setup();
    const calls: string[] = [];
    invoke.mockImplementation(
      fakeBackend({
        get_today: () => todayView({ focus: [a, c] }),
        move_ticket: (args) => {
          const input = args.input as { id: string; status: string };
          calls.push(`move ${input.id} ${input.status}`);
          return { ...a, status: input.status };
        },
        plan_remove: (args) => {
          calls.push(`remove ${String(args.ticketId)}`);
          return null;
        },
      }),
    );
    renderToday();
    await user.click(await screen.findByRole("checkbox", { name: "Mark done: Wire bubble detection" }));
    await user.click(screen.getByRole("button", { name: "Remove PG-3 from today" }));
    expect(calls).toEqual(["move a done", "remove c"]);
  });

  it("shows an empty state with nothing planned", async () => {
    invoke.mockImplementation(fakeBackend({}));
    renderToday();
    expect(await screen.findByText("Nothing planned yet")).toBeTruthy();
    expect(screen.getByText("Nothing to suggest")).toBeTruthy();
  });

  it("shows the due counts in the card header and opens the filtered list", async () => {
    invoke.mockImplementation(
      fakeBackend({ get_today: () => todayView({ due: [b], overdue_count: 1, due_week_count: 3 }) }),
    );
    renderToday();
    const overdue = await screen.findByRole("button", { name: "1 overdue" });
    expect(overdue.getAttribute("title")).toBe("Show overdue tasks in active projects");
    expect(screen.getByRole("button", { name: "3 due this week" })).toBeTruthy();
    await userEvent.click(overdue);
    expect(useNav.getState().route).toEqual({ name: "list", due: "overdue" });
  });

  it("shows five due tasks, then Show all", async () => {
    const many = Array.from({ length: 7 }, (_, i) =>
      ticket({ id: `d${i}`, key: `PG-${10 + i}`, title: `Late ${i}`, due_date: "2026-12-01" }),
    );
    invoke.mockImplementation(fakeBackend({ get_today: () => todayView({ due: many, overdue_count: 7 }) }));
    renderToday();
    const card = await screen.findByRole("region", { name: "Overdue and due soon" });
    expect(card.textContent).toContain("Late 4");
    expect(card.textContent).not.toContain("Late 5");
    await userEvent.click(screen.getByRole("button", { name: "Show all 7" }));
    expect(card.textContent).toContain("Late 6");
  });

  it("hides the due card when nothing is due", async () => {
    invoke.mockImplementation(fakeBackend({ get_today: () => todayView() }));
    renderToday();
    await screen.findByText("Done today");
    expect(screen.queryByRole("region", { name: "Overdue and due soon" })).toBeNull();
  });

  it("colours due chips: danger overdue, warning within 3 days", () => {
    const today = "2026-12-09";
    expect(dueLabel("2026-12-07", today).cls).toContain("chip-bad");
    expect(dueLabel("2026-12-09", today).cls).toContain("chip-warn");
    expect(dueLabel("2026-12-12", today).cls).toContain("chip-warn");
    expect(dueLabel("2026-12-13", today).cls).toBe("chip");
  });
});
