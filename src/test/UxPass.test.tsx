// The UI and UX pass: the ⋯ menus, Inbox Undo,
// sortable tables, the New task title message and the task page's Due field.
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, project, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
  convertFileSrc: (p: string) => p,
}));

const { InboxScreen } = await import("../screens/TriageScreens");
const { ProjectHeader } = await import("../components/ProjectHeader");
const { TicketTable } = await import("../components/TicketTable");
const { NewTicketDialog } = await import("../components/NewTicketDialog");
const { ConfirmHost } = await import("../components/Dialog");
const { queryClient } = await import("../store/queries");
const { useToasts } = await import("../store/toast");
const { useUi } = await import("../store/ui");

function wrap(ui: React.ReactNode) {
  return render(
    <QueryClientProvider client={queryClient}>
      {ui}
      <ConfirmHost />
    </QueryClientProvider>,
  );
}

describe("UI and UX pass", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
    useToasts.setState({ toast: null });
  });

  it("puts rare project actions behind ⋯, with Delete last", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({}));
    wrap(<ProjectHeader p={project()} view="board" />);
    expect(screen.queryByRole("button", { name: "Pause" })).toBeNull();
    expect(screen.getByRole("button", { name: "Edit" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /More actions for/ }));
    const items = within(screen.getByRole("menu")).getAllByRole("menuitem").map((b) => b.textContent);
    expect(items).toEqual(["Labels", "Board columns…", "Pause project", "Archive project", "Delete project…"]);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("sends an Inbox item on and offers Undo", async () => {
    const user = userEvent.setup();
    const moves: string[] = [];
    const item = ticket({ id: "a", key: "PG-1", title: "Try a cache", status: "inbox" });
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: () => [item],
        move_ticket: (args) => {
          const i = args.input as { id: string; status: string };
          moves.push(`${i.id}:${i.status}`);
          return { ...item, status: i.status };
        },
      }),
    );
    wrap(<InboxScreen />);
    await user.click(await screen.findByRole("button", { name: "Move PG-1 to Ready" }));
    await waitFor(() => expect(useToasts.getState().toast?.text).toBe("Sent PG-1 to Ready in Panelglass"));
    useToasts.getState().toast?.actions?.[0].run();
    await waitFor(() => expect(moves).toEqual(["a:todo", "a:inbox"]));
    // Delete is in the row's ⋯ menu, not beside Park.
    expect(screen.queryByRole("button", { name: "Delete PG-1" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "More actions for PG-1" }));
    expect(screen.getByRole("menuitem", { name: "Delete…" })).toBeTruthy();
  });

  it("sorts the table by a column, then reverses, then clears", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({}));
    const rows = [
      ticket({ id: "1", key: "PG-1", title: "Low one", priority: "low" }),
      ticket({ id: "2", key: "PG-2", title: "Urgent one", priority: "urgent" }),
      ticket({ id: "3", key: "PG-3", title: "Medium one", priority: "medium" }),
    ];
    wrap(<TicketTable tickets={rows} showProject={false} />);
    const keys = () => screen.getAllByRole("row").slice(1).map((r) => r.querySelector(".key")?.textContent);
    expect(keys()).toEqual(["PG-1", "PG-2", "PG-3"]);
    await user.click(screen.getByRole("button", { name: /Priority/ }));
    expect(keys()).toEqual(["PG-2", "PG-3", "PG-1"]);
    expect(screen.getByRole("columnheader", { name: /Priority/ }).getAttribute("aria-sort")).toBe("ascending");
    await user.click(screen.getByRole("button", { name: /Priority/ }));
    expect(keys()).toEqual(["PG-1", "PG-3", "PG-2"]);
    await user.click(screen.getByRole("button", { name: /Priority/ }));
    expect(keys()).toEqual(["PG-1", "PG-2", "PG-3"]);
  });

  it("explains an empty title instead of a dimmed Create", async () => {
    const user = userEvent.setup();
    const created: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        create_ticket: (args) => {
          created.push(args.input);
          return ticket();
        },
      }),
    );
    useUi.getState().openNewTicket();
    wrap(<NewTicketDialog />);
    const create = await screen.findByRole("button", { name: "Create" });
    expect(create.hasAttribute("disabled")).toBe(false);
    await user.click(create);
    expect(screen.getByText("Add a title to create the task.")).toBeTruthy();
    expect(screen.getByLabelText("Title").getAttribute("aria-invalid")).toBe("true");
    expect(created).toEqual([]);
    useUi.getState().closeNewTicket();
  });
});
