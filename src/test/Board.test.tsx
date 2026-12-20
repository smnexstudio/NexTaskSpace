import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { BoardScreen, positionAt } = await import("../screens/BoardScreen");
const { ConfirmHost } = await import("../components/Dialog");
const { queryClient } = await import("../store/queries");

const tickets = [
  ticket({ id: "a", key: "PG-1", title: "Wire bubble detection", status: "in_progress", position: 1024 }),
  ticket({ id: "b", key: "PG-2", title: "Export reader pages", status: "todo", position: 1024 }),
  ticket({ id: "c", key: "PG-3", title: "Fix crash", status: "todo", position: 2048, type: "bug", blocked: true }),
];

function renderBoard() {
  return render(
    <QueryClientProvider client={queryClient}>
      <BoardScreen />
      <ConfirmHost />
    </QueryClientProvider>,
  );
}

describe("board", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("filters by due date", async () => {
    const seen: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: (args?: Record<string, unknown>) => {
          seen.push((args?.filter as { due?: string } | undefined)?.due);
          return tickets;
        },
      }),
    );
    renderBoard();
    await screen.findByText("Fix crash");
    await userEvent.selectOptions(screen.getByLabelText("Due"), "overdue");
    await waitFor(() => expect(seen).toContain("overdue"));
  });

  it("puts tickets in their status columns", async () => {
    invoke.mockImplementation(fakeBackend({ list_tickets: () => tickets }));
    renderBoard();
    await screen.findByRole("article", { name: /PG-2/ });
    const ready = screen.getByRole("region", { name: "Ready" });
    expect(ready.textContent).toContain("PG-2");
    expect(ready.textContent).toContain("PG-3");
    expect(screen.getByRole("region", { name: "In progress" }).textContent).toContain("PG-1");
    expect(screen.getByRole("region", { name: "Done this week" })).toBeTruthy();
    expect(screen.getByText("Blocked")).toBeTruthy();
  });

  it("moves a card with Alt+Right and asks before going over the WIP limit", async () => {
    const user = userEvent.setup();
    const moves: Record<string, unknown>[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: () => tickets,
        counts: () => ({ inbox: 0, parked: 0, in_progress: 3, active_projects: 1 }),
        move_ticket: (args) => {
          const input = args.input as Record<string, unknown>;
          moves.push(input);
          if (input.status === "in_progress" && !input.confirm_over_wip) {
            throw { code: "wip_limit", message: "The WIP limit is 3 tickets in progress and 3 are already in progress." };
          }
          return ticket({ id: "b", status: "in_progress" });
        },
      }),
    );
    renderBoard();
    const card = await screen.findByRole("article", { name: /PG-2/ });
    expect(screen.getByText("In progress 3 of 3, at limit")).toBeTruthy();
    card.focus();
    await user.keyboard("{Alt>}{ArrowRight}{/Alt}");

    const dialog = await screen.findByRole("dialog", { name: "Over the WIP limit" });
    expect(dialog.textContent).toContain("Move PG-2 to In progress anyway?");
    await user.click(screen.getByRole("button", { name: "Move anyway" }));
    await waitFor(() => expect(moves).toHaveLength(2));
    expect(moves[0]).toMatchObject({ id: "b", status: "in_progress" });
    expect(moves[1]).toMatchObject({ id: "b", status: "in_progress", confirm_over_wip: true });
  });

  it("cancelling the WIP dialog does not move the card", async () => {
    const user = userEvent.setup();
    let calls = 0;
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: () => tickets,
        move_ticket: () => {
          calls++;
          throw { code: "wip_limit", message: "At limit." };
        },
      }),
    );
    renderBoard();
    const card = await screen.findByRole("article", { name: /PG-2/ });
    card.focus();
    await user.keyboard("{Alt>}{ArrowRight}{/Alt}");
    await user.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(calls).toBe(1);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("has no Backlog column, and a project board shows its own columns", async () => {
    const user = userEvent.setup();
    const moves: Record<string, unknown>[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: () => [
          ...tickets,
          ticket({ id: "d", key: "PG-4", title: "Build the reader", status: "in_progress", board_column_id: "c-build", board_column: "Build" }),
        ],
        list_board_columns: () => ({
          stage_names: { done: "Shipped" },
          columns: [{ id: "c-build", stage: "in_progress", name: "Build" }],
        }),
        move_ticket: (args) => {
          moves.push(args.input as Record<string, unknown>);
          return ticket({ id: "a", status: "in_progress" });
        },
      }),
    );
    render(
      <QueryClientProvider client={queryClient}>
        <BoardScreen projectId="p1" />
      </QueryClientProvider>,
    );
    const build = await screen.findByRole("region", { name: /^Build/ });
    await waitFor(() => expect(build.textContent).toContain("PG-4"));
    expect(screen.getByRole("region", { name: "In progress" }).textContent).not.toContain("PG-4");
    expect(screen.getByRole("region", { name: "Shipped" })).toBeTruthy();
    expect(screen.queryByRole("region", { name: "Backlog" })).toBeNull();
    // Alt+Right from In progress goes to Build: same status, the custom column.
    const card = screen.getByRole("article", { name: /PG-1/ });
    card.focus();
    await user.keyboard("{Alt>}{ArrowRight}{/Alt}");
    await waitFor(() => expect(moves).toHaveLength(1));
    expect(moves[0]).toMatchObject({ id: "a", status: "in_progress", board_column_id: "c-build" });
  });

  it("computes drop positions between neighbours", () => {
    const col = [ticket({ position: 1024 }), ticket({ position: 2048 })];
    expect(positionAt(col, 0)).toBe(0);
    expect(positionAt(col, 1)).toBe(1536);
    expect(positionAt(col, 2)).toBe(3072);
    expect(positionAt([], 0)).toBe(1024);
  });
});
