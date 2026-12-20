// Round 2: the project Backlog lists unfinished tasks only, removing a task
// from Today's focus says where it went, and the profile picture.
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TicketFilter } from "../bindings/TicketFilter";
import { fakeBackend, ticket, todayView } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { ListScreen } = await import("../screens/ListScreen");
const { TodayScreen } = await import("../screens/TodayScreen");
const { Toasts } = await import("../components/Toasts");
const { UserAvatar } = await import("../components/UserAvatar");
const { useToasts } = await import("../store/toast");
const { queryClient } = await import("../store/queries");

function renderWith(node: React.ReactNode) {
  return render(<QueryClientProvider client={queryClient}>{node}</QueryClientProvider>);
}

describe("round 2", () => {
  afterEach(() => {
    cleanup();
    act(() => useToasts.setState({ toast: null }));
  });
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("lists unfinished tasks in a project's Backlog, with a Status filter and Ready", async () => {
    const user = userEvent.setup();
    const filters: TicketFilter[] = [];
    const moves: Record<string, unknown>[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: (a) => {
          const f = a.filter as TicketFilter;
          filters.push(f);
          return [
            ticket({ id: "a", key: "PG-1", title: "Not started", status: "backlog" }),
            ticket({ id: "b", key: "PG-2", title: "Waiting", status: "in_progress", blocked: true }),
          ];
        },
        move_ticket: (a) => {
          moves.push(a.input as Record<string, unknown>);
          return ticket({ id: "a", status: "todo" });
        },
      }),
    );
    renderWith(<ListScreen projectId="p1" />);
    await screen.findByText("Not started");
    expect(filters[0].statuses).toEqual(["backlog", "todo", "in_progress", "review"]);
    // No Open / Done / All switch on a project's Backlog.
    expect(screen.queryByRole("group", { name: "Show" })).toBeNull();
    // Ready only on rows that are not started.
    expect(screen.queryByRole("button", { name: "Move PG-2 to Ready" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Move PG-1 to Ready" }));
    await waitFor(() => expect(moves[0]).toMatchObject({ id: "a", status: "todo" }));

    await user.selectOptions(screen.getByLabelText("Status"), "review");
    await waitFor(() => expect(filters[filters.length - 1]?.statuses).toEqual(["review"]));
    await user.selectOptions(screen.getByLabelText("Status"), "blocked");
    await waitFor(() => expect(screen.queryByText("Not started")).toBeNull());
    expect(screen.getByText("Waiting")).toBeTruthy();
  });

  it("keeps the Open / Done / All switch on All tasks", async () => {
    invoke.mockImplementation(fakeBackend({}));
    renderWith(<ListScreen />);
    expect(await screen.findByRole("group", { name: "Show" })).toBeTruthy();
    expect(screen.queryByLabelText("Status")).toBeNull();
  });

  it("says where a task went when it leaves Today's focus, with Undo", async () => {
    const user = userEvent.setup();
    const t = ticket({ id: "f", key: "PG-8", title: "Focus task", due_date: "2026-12-01" });
    let focus = [t];
    const added: string[] = [];
    invoke.mockImplementation(
      fakeBackend({
        get_today: () => todayView({ focus, due: focus.length ? [] : [t] }),
        plan_remove: () => {
          focus = [];
          return null;
        },
        plan_add: (a) => {
          added.push(a.ticketId as string);
          return null;
        },
      }),
    );
    renderWith(
      <>
        <TodayScreen />
        <Toasts />
      </>,
    );
    const remove = await screen.findByRole("button", { name: "Remove PG-8 from today" });
    await user.click(remove);
    expect(await screen.findByText("PG-8 moved back to Overdue and due soon")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(added).toEqual(["f"]));
  });

  it("shows the profile picture, or the initial without one", async () => {
    invoke.mockImplementation(fakeBackend({ get_profile_picture: () => "data:image/png;base64,iVBORw0KGgo=" }));
    const { container } = renderWith(<UserAvatar name="Sam" />);
    await waitFor(() => expect(container.querySelector("img")?.getAttribute("src")).toContain("data:image/png"));
    cleanup();
    queryClient.clear();
    invoke.mockImplementation(fakeBackend({}));
    renderWith(<UserAvatar name="sam" />);
    expect(await screen.findByText("S")).toBeTruthy();
  });
});
