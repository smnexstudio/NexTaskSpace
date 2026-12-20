// The review fixes: board columns, merged toasts, paused-project guard,
// capture from the palette and Inbox focus.
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, project, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { boardColumns, columnKeyOf } = await import("../screens/BoardScreen");
const { notifyCreated } = await import("../lib/created");
const { useToasts } = await import("../store/toast");
const { useUi } = await import("../store/ui");
const { useNav } = await import("../store/nav");
const { NewTicketDialog } = await import("../components/NewTicketDialog");
const { CommandPalette } = await import("../components/CommandPalette");
const { InboxScreen } = await import("../screens/TriageScreens");
const { Toasts } = await import("../components/Toasts");
const { queryClient } = await import("../store/queries");

function renderWith(node: React.ReactNode) {
  return render(<QueryClientProvider client={queryClient}>{node}</QueryClientProvider>);
}

describe("review fixes", () => {
  afterEach(() => {
    cleanup();
    useToasts.setState({ toast: null });
    useUi.setState({ newTicket: null, paletteOpen: false });
  });
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
    localStorage.clear();
  });

  it("lays out stages with their custom columns, and places cards", () => {
    const setup = {
      stage_names: { done: "Shipped" },
      columns: [
        { id: "c-qa", stage: "review" as const, name: "QA" },
        { id: "c-build", stage: "in_progress" as const, name: "Build" },
      ],
    };
    const cols = boardColumns(setup);
    expect(cols.map((c) => c.title)).toEqual(["Ready", "In progress", "Build", "Review", "QA", "Shipped"]);
    expect(boardColumns().map((c) => c.title)).toEqual(["Ready", "In progress", "Review", "Done this week"]);
    expect(columnKeyOf({ status: "in_progress", board_column_id: "c-build" }, cols)).toBe("c-build");
    // A column of another stage, or one the board no longer has, falls back to the stage.
    expect(columnKeyOf({ status: "review", board_column_id: "c-build" }, cols)).toBe("review");
    expect(columnKeyOf({ status: "todo", board_column_id: "gone" }, cols)).toBe("todo");
  });

  it("merges tasks created in a row into one toast with one undo", async () => {
    invoke.mockImplementation(fakeBackend({ delete_ticket: () => null }));
    renderWith(<Toasts />);
    act(() => {
      for (let i = 1; i <= 5; i++) notifyCreated(ticket({ id: `t${i}`, key: `PG-${i}` }));
    });
    expect(screen.getAllByRole("status")).toHaveLength(1);
    expect(screen.getByText("5 tasks created")).toBeTruthy();
    expect(screen.getByText("PG-1 to PG-5")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Undo all" }));
    await waitFor(() => expect(invoke.mock.calls.filter(([c]) => c === "delete_ticket")).toHaveLength(5));
  });

  it("does not start a new task in a paused project, and warns if one is picked", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({
        list_projects: () => [
          project(),
          project({ id: "p2", key: "MM", name: "Memora", status: "paused" }),
        ],
      }),
    );
    useNav.setState({ route: { name: "project", id: "p2", view: "board" } });
    act(() => useUi.getState().openNewTicket());
    renderWith(<NewTicketDialog />);
    const select = (await screen.findByLabelText("Project")) as HTMLSelectElement;
    await waitFor(() => expect(select.value).toBe("p1"));
    expect(screen.getByText(/Memora is paused, so Panelglass is selected/)).toBeTruthy();
    await user.selectOptions(select, "p2");
    expect(screen.getByText(/won't appear on Today/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Create in Memora" })).toBeTruthy();
  });

  it("captures typed text to the Inbox with Enter from the palette", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({ capture_ticket: () => ticket({ id: "n", key: "PG-9", status: "inbox" }) }),
    );
    act(() => useUi.getState().openPalette());
    renderWith(
      <>
        <CommandPalette />
        <Toasts />
      </>,
    );
    await user.type(screen.getByRole("combobox"), "fix login redirect");
    expect(screen.getAllByRole("option")[0].textContent).toContain("Send “fix login redirect” to Inbox");
    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("capture_ticket", { text: "fix login redirect", projectId: null }),
    );
    expect(await screen.findByText("PG-9 sent to Inbox")).toBeTruthy();
  });

  it("focuses the first Inbox row on open so the keys work at once", async () => {
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: () => [
          ticket({ id: "a", key: "PG-1", title: "First idea", status: "inbox", created_at: 2 }),
          ticket({ id: "b", key: "PG-2", title: "Second idea", status: "inbox", created_at: 1 }),
        ],
      }),
    );
    renderWith(<InboxScreen />);
    await waitFor(() => expect(document.activeElement?.getAttribute("aria-label")).toBe("PG-1 First idea"));
  });
});
