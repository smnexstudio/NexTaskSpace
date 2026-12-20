// Swimlanes on a project board: grouping, folding, and a drop into another
// lane that sets the card's epic, with Undo.
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Epic } from "../bindings/Epic";
import { buildLanes } from "../lib/lanes";
import { fakeBackend, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { BoardScreen } = await import("../screens/BoardScreen");
const { Toasts } = await import("../components/Toasts");
const { useToasts } = await import("../store/toast");
const { queryClient } = await import("../store/queries");

const epic = (id: string, title: string, status: Epic["status"] = "active"): Epic => ({
  id,
  project_id: "p1",
  title,
  color: "#8d91f6",
  description: "",
  status,
});
const epics = [epic("e1", "Checkout"), epic("e2", "Search")];
const tickets = [
  ticket({ id: "a", key: "PG-1", title: "Cart drawer", status: "todo", epic_id: "e1", position: 1024 }),
  ticket({ id: "b", key: "PG-2", title: "Search filters", status: "in_progress", epic_id: "e2", position: 1024 }),
  ticket({ id: "c", key: "PG-3", title: "Size guide", status: "todo", epic_id: null, position: 2048 }),
];

function renderBoard() {
  return render(
    <QueryClientProvider client={queryClient}>
      <BoardScreen projectId="p1" />
      <Toasts />
    </QueryClientProvider>,
  );
}

const dt = { effectAllowed: "", dropEffect: "", setData: () => {} };

describe("swimlanes", () => {
  afterEach(() => {
    cleanup();
    act(() => useToasts.setState({ toast: null }));
  });
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
    localStorage.clear();
  });

  it("groups the board by epic, folds a lane and remembers the choice", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ list_tickets: () => tickets, list_epics: () => epics }));
    renderBoard();
    await screen.findByText("Cart drawer");
    await user.click(screen.getByRole("button", { name: "Epic" }));

    const cell = await screen.findByRole("region", { name: "Ready, Checkout" });
    expect(cell.textContent).toContain("PG-1");
    expect(screen.getByRole("region", { name: "In progress, Search" }).textContent).toContain("PG-2");
    expect(screen.getByRole("region", { name: "Ready, No epic" }).textContent).toContain("PG-3");
    expect(localStorage.getItem("nts.boardLanes.p1")).toBe("epic");

    const toggle = screen.getByRole("button", { name: /^Search/ });
    await user.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(toggle.textContent).toContain("1 task · 0 / 1 / 0 / 0");
    expect(screen.queryByRole("region", { name: "In progress, Search" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "None" }));
    expect(screen.getByRole("region", { name: "Ready" }).textContent).toContain("PG-3");
    expect(localStorage.getItem("nts.boardLanes.p1")).toBeNull();
  });

  it("sets the epic of a card dropped into another lane, with Undo", async () => {
    const user = userEvent.setup();
    localStorage.setItem("nts.boardLanes.p1", "epic");
    const moves: Record<string, unknown>[] = [];
    const patches: Record<string, unknown>[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: () => tickets,
        list_epics: () => epics,
        move_ticket: (a) => {
          moves.push(a.input as Record<string, unknown>);
          return ticket({ id: "c" });
        },
        update_ticket: (a) => {
          patches.push(a.patch as Record<string, unknown>);
          return ticket({ id: "c" });
        },
      }),
    );
    renderBoard();
    const card = await screen.findByRole("article", { name: /PG-3/ });
    const target = screen.getByRole("region", { name: "In progress, Checkout" });
    fireEvent.dragStart(card, { dataTransfer: dt });
    fireEvent.dragOver(target, { dataTransfer: dt });
    fireEvent.drop(target, { dataTransfer: dt });

    await waitFor(() => expect(patches).toEqual([{ epic_id: "e1" }]));
    expect(moves[0]).toMatchObject({ id: "c", status: "in_progress", board_column_id: "" });
    await user.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(patches[1]).toEqual({ epic_id: null }));
    await waitFor(() => expect(moves[1]).toMatchObject({ id: "c", status: "todo", position: 2048 }));
  });

  it("builds lanes: active epics, finished ones still in use, then No epic", () => {
    const all = [...epics, epic("e3", "Old", "done"), epic("e4", "Older", "done")];
    const lanes = buildLanes("epic", all, [{ epic_id: "e3" }]);
    expect(lanes.map((l) => l.title)).toEqual(["Checkout", "Search", "Old", "No epic"]);
    const none = lanes[lanes.length - 1];
    expect(none.match({ epic_id: "e4", priority: "low", type: "task" })).toBe(true);
    expect(buildLanes("priority", [], []).map((l) => l.key)).toEqual(["urgent", "high", "medium", "low"]);
    expect(buildLanes("none", all, [])).toEqual([]);
  });
});
