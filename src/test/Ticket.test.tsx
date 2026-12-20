import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TicketDetail } from "../bindings/TicketDetail";
import { fakeBackend, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
  convertFileSrc: (p: string, proto: string) => `http://${proto}.localhost/${p}`,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));

const { TicketScreen } = await import("../screens/TicketScreen");
const { ConfirmHost, PromptHost } = await import("../components/Dialog");
const { useNav } = await import("../store/nav");
const { queryClient } = await import("../store/queries");
const { applyDataChanged, useLive } = await import("../store/live");

const doc = (text: string) =>
  JSON.stringify({ type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text }] }] });

function detail(over: Partial<TicketDetail> = {}): TicketDetail {
  return {
    ticket: ticket({ id: "t1", key: "PG-44", title: "Wire bubble detection" }),
    description_json: doc("Detect speech bubbles at import."),
    epic: null,
    comments: [
      {
        id: "c1",
        ticket_id: "t1",
        body_json: doc("Picked the small model."),
        author: "Claude",
        is_agent: true,
        created_at: Date.now() - 3_600_000,
        edited_at: null,
      },
    ],
    attachments: [
      {
        id: "a1",
        ticket_id: "t1",
        sha256: "ab".repeat(32),
        filename: "bubble-overlay.webp",
        mime: "image/webp",
        size: 48_000,
        width: 800,
        height: 600,
        created_at: 0,
      },
    ],
    ...over,
  };
}

function renderTicket() {
  return render(
    <QueryClientProvider client={queryClient}>
      <TicketScreen id="t1" />
      <ConfirmHost />
      <PromptHost />
    </QueryClientProvider>,
  );
}

describe("ticket detail", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("renders the description, agent comments and attachments", async () => {
    invoke.mockImplementation(fakeBackend({ get_ticket: () => detail(), list_epics: () => [] }));
    renderTicket();
    expect(await screen.findByText("Detect speech bubbles at import.")).toBeTruthy();
    expect(screen.getByText("Picked the small model.")).toBeTruthy();
    expect(screen.getByText("agent")).toBeTruthy();
    // Agent comments can't be edited or deleted.
    const c = screen.getByRole("article", { name: "Comment by Claude" });
    expect(c.textContent).not.toContain("Edit");
    expect(c.textContent).not.toContain("Delete");
    expect(screen.getByText("bubble-overlay.webp")).toBeTruthy();
    expect(screen.getByText("47 KB")).toBeTruthy();
  });

  it("posts a comment with Ctrl+Enter", async () => {
    const user = userEvent.setup();
    const posted: string[] = [];
    invoke.mockImplementation(
      fakeBackend({
        get_ticket: () => detail({ comments: [] }),
        list_epics: () => [],
        add_comment: (args) => {
          posted.push(String(args.bodyJson));
          return null;
        },
      }),
    );
    renderTicket();
    await user.click(await screen.findByRole("button", { name: /Add a comment/ }));
    await screen.findByRole("textbox", { name: "Add a comment" });
    // Comments have the same blocks as descriptions: tables, code, images.
    for (const b of ["Table", "Code block", "Insert image"]) expect(screen.getByRole("button", { name: b })).toBeTruthy();
    await user.keyboard("Looks good");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Comment" }).hasAttribute("disabled")).toBe(false),
    );
    await user.keyboard("{Control>}{Enter}{/Control}");
    await waitFor(() => expect(posted).toHaveLength(1));
    expect(JSON.parse(posted[0]).content[0].content[0].text).toBe("Looks good");
  });

  it("has Comments and History tabs, no Activity tab", async () => {
    invoke.mockImplementation(fakeBackend({ get_ticket: () => detail(), list_epics: () => [], ticket_history: () => [] }));
    renderTicket();
    await screen.findByRole("tab", { name: /Comments/ });
    const tabs = screen.getAllByRole("tab").map((t) => t.textContent?.replace(/\d+/g, "").trim());
    expect(tabs).toEqual(["Comments", "History"]);
  });

  it("shows the description read-only until Edit, then saves once", async () => {
    const user = userEvent.setup();
    const saves: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        get_ticket: () => detail(),
        list_epics: () => [],
        update_ticket: (args) => {
          saves.push(args.patch);
          return ticket();
        },
      }),
    );
    renderTicket();
    await screen.findByText("Detect speech bubbles at import.");
    // No toolbar and no editable description in the read view.
    expect(screen.queryByRole("toolbar", { name: "Formatting" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
    await user.keyboard("e");
    expect(await screen.findByText("Editing")).toBeTruthy();
    expect(screen.getByRole("toolbar", { name: "Formatting" })).toBeTruthy();
    await user.click(screen.getByRole("textbox", { name: "Description" }));
    await user.keyboard(" More detail.");
    expect(await screen.findByText("Unsaved changes")).toBeTruthy();
    // No autosave while editing.
    await new Promise((r) => setTimeout(r, 1000));
    expect(saves).toHaveLength(0);
    await user.keyboard("{Control>}{Enter}{/Control}");
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(JSON.stringify(saves[0])).toContain("More detail.");
    await waitFor(() => expect(screen.queryByText("Editing")).toBeNull());
  });

  it("asks before discarding description changes on Esc", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ get_ticket: () => detail(), list_epics: () => [] }));
    renderTicket();
    await user.click(await screen.findByRole("button", { name: /^Edit/ }));
    await screen.findByText("Editing");
    await user.click(screen.getByRole("textbox", { name: "Description" }));
    await user.keyboard(" typo");
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("dialog", { name: /Discard your description changes/ })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Discard" }));
    await waitFor(() => expect(screen.queryByText("Editing")).toBeNull());
  });

  it("asks to save before leaving the ticket with unsaved edits", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ get_ticket: () => detail(), list_epics: () => [] }));
    useNav.setState({ route: { name: "ticket", id: "t1" }, guard: null });
    renderTicket();
    await user.click(await screen.findByRole("button", { name: /^Edit/ }));
    await screen.findByText("Editing");
    await user.click(screen.getByRole("textbox", { name: "Description" }));
    await user.keyboard(" more");
    await screen.findByText("Unsaved changes");
    useNav.getState().go({ name: "today" });
    expect(await screen.findByRole("dialog", { name: "Save changes?" })).toBeTruthy();
    expect(useNav.getState().route).toEqual({ name: "ticket", id: "t1" });
    await user.click(screen.getByRole("button", { name: "Keep editing" }));
    expect(useNav.getState().route).toEqual({ name: "ticket", id: "t1" });
  });

  it("shows History with before and after for fields, description, comments and files", async () => {
    const now = Date.now();
    const ev = (over: Record<string, unknown>) => ({
      ticket_id: "t1",
      at: now,
      actor: "user",
      batch_id: `b-${String(over.id)}`,
      old_text: null,
      new_text: null,
      old_revision: null,
      new_revision: null,
      old_body: null,
      new_body: null,
      undone_of: null,
      undone: false,
      can_undo: false,
      lost: false,
      ...over,
    });
    const history = [
      ev({ id: "e7", field: "comment_edit", field_label: "Comment", old_body: "Shows the old total", new_body: "Shows the new total", can_undo: true }),
      ev({ id: "e6", field: "status", field_label: "Status", old_text: "In progress", new_text: "Review", actor: "agent:Claude", batch_id: "b5", can_undo: true }),
      ev({ id: "e5", field: "priority", field_label: "Priority", old_text: "Medium", new_text: "High", actor: "agent:Claude", batch_id: "b5" }),
      ev({ id: "e4", field: "description", field_label: "Description", old_body: "Keep this\nOld line", new_body: "Keep this\nNew line", can_undo: true }),
      ev({ id: "e3", field: "comment_delete", field_label: "Comment", old_body: "Probably caching", can_undo: true }),
      ev({ id: "e2", field: "attachment", field_label: "Files", new_text: "trace.log" }),
      ev({ id: "e1", field: "created", field_label: "Created", new_text: "Wire bubble detection", at: now - 3 * 86_400_000 }),
    ];
    const undo = vi.fn();
    invoke.mockImplementation(
      fakeBackend({
        get_ticket: () => detail(),
        list_epics: () => [],
        ticket_history: () => history,
        undo_ticket_event: (a?: Record<string, unknown>) => undo(a?.id),
      }),
    );
    renderTicket();
    await userEvent.click(await screen.findByRole("tab", { name: /History/ }));
    const panel = await screen.findByRole("tabpanel");
    // Fields one change made together share a card, old → new.
    const fields = await within(panel).findByText("Status");
    const card = fields.closest("li") as HTMLElement;
    expect(within(card).getByText("Review", { selector: "ins" })).toBeTruthy();
    expect(within(card).getByText("Priority")).toBeTruthy();
    expect(within(card).getByText("Medium", { selector: "del" })).toBeTruthy();
    expect(within(card).getByText("High", { selector: "ins" })).toBeTruthy();
    expect(within(panel).getByText("Claude", { selector: ".chip-info" })).toBeTruthy();
    expect(within(panel).getByText("Today", { selector: "h3" })).toBeTruthy();

    // Comment edit: the words that changed.
    expect(within(panel).getByText("Comment edited")).toBeTruthy();
    expect(within(panel).getByText("old", { selector: "del" })).toBeTruthy();
    expect(within(panel).getByText("new", { selector: "ins" })).toBeTruthy();
    // Description: the lines that changed.
    expect(within(panel).getByText("Old line", { exact: false, selector: ".hd-line-del" })).toBeTruthy();
    expect(within(panel).getByText("1 line changed")).toBeTruthy();
    // Deleted comment keeps its text, with Restore.
    expect(within(panel).getByText("Probably caching")).toBeTruthy();
    await userEvent.click(within(panel).getByRole("button", { name: "Restore" }));
    await waitFor(() => expect(undo).toHaveBeenCalledWith("e3"));
    expect(within(panel).getByText("trace.log")).toBeTruthy();

    // Filters.
    await userEvent.click(within(panel).getByRole("button", { name: "Files" }));
    expect(within(panel).queryByText("Comment edited")).toBeNull();
    expect(within(panel).getByText("File added")).toBeTruthy();
    await userEvent.click(within(panel).getByRole("button", { name: "All" }));
    await userEvent.selectOptions(within(panel).getByLabelText("Changed by"), "agent:Claude");
    expect(within(panel).queryByText("Description edited")).toBeNull();
    await userEvent.selectOptions(within(panel).getByLabelText("Changed by"), "all");

    // Undo on a combined card undoes its undoable change.
    const again = within(panel).getByText("Status").closest("li") as HTMLElement;
    await userEvent.click(within(again).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(undo).toHaveBeenCalledWith("e6"));

    // Compare opens side by side.
    await userEvent.click(within(panel).getAllByRole("button", { name: "Compare" })[1]);
    const dialog = await screen.findByRole("dialog", { name: "Description changes" });
    expect(within(dialog).getByText("New line")).toBeTruthy();
  });

  it("marks an edit that sync replaced, and Use this version puts it back", async () => {
    const now = Date.now();
    const ev = (over: Record<string, unknown>) => ({
      ticket_id: "t1",
      at: now,
      actor: "user",
      batch_id: `b-${String(over.id)}`,
      old_text: null,
      new_text: null,
      old_revision: null,
      new_revision: null,
      old_body: null,
      new_body: null,
      undone_of: null,
      undone: false,
      can_undo: false,
      lost: false,
      ...over,
    });
    const history = [
      ev({ id: "e2", field: "title", field_label: "Title", old_text: "Old", new_text: "From the laptop", can_undo: true }),
      ev({ id: "e1", field: "title", field_label: "Title", old_text: "Old", new_text: "From the desk", at: now - 1000, lost: true }),
    ];
    const restore = vi.fn();
    invoke.mockImplementation(
      fakeBackend({
        get_ticket: () => detail(),
        list_epics: () => [],
        ticket_history: () => history,
        restore_ticket_event: (a?: Record<string, unknown>) => restore(a?.id),
      }),
    );
    renderTicket();
    await userEvent.click(await screen.findByRole("tab", { name: /History/ }));
    const panel = await screen.findByRole("tabpanel");
    const lost = (await within(panel).findByText("From the desk")).closest("li") as HTMLElement;
    expect(lost.className).toContain("is-lost");
    expect(within(lost).getByText("Not kept")).toBeTruthy();
    expect(within(lost).getByText(/sync kept its later edit/)).toBeTruthy();
    const kept = within(panel).getByText("From the laptop").closest("li") as HTMLElement;
    expect(within(kept).queryByRole("button", { name: "Use this version" })).toBeNull();
    await userEvent.click(within(lost).getByRole("button", { name: "Use this version" }));
    await waitFor(() => expect(restore).toHaveBeenCalledWith("e1"));
  });

  it("shows Changed elsewhere while editing, with Reload and Keep mine", async () => {
    const user = userEvent.setup();
    let body = doc("Detect speech bubbles at import.");
    const saves: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        get_ticket: () => detail({ description_json: body }),
        list_epics: () => [],
        update_ticket: (args) => {
          saves.push(args.patch);
          return ticket();
        },
      }),
    );
    useLive.setState({ recent: {} });
    renderTicket();
    await screen.findByText("Detect speech bubbles at import.");
    await user.keyboard("e");
    await user.click(await screen.findByRole("textbox", { name: "Description" }));
    await user.keyboard(" Mine.");

    // Claude changes the description; the watcher reports it.
    body = doc("Claude rewrote this.");
    applyDataChanged({ tickets: [{ ticket_id: "t1", actor: "agent:Claude", at: Date.now() }], other: false });
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByRole("alert").textContent).toContain("Claude updated");
    expect(screen.getByText("Updated by Claude just now")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);

    await user.click(screen.getByRole("button", { name: "Keep mine" }));
    expect(screen.queryByRole("alert")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(JSON.stringify(saves[0])).toContain("Mine.");
  });

  it("Reload drops my draft and loads the new text", async () => {
    const user = userEvent.setup();
    let body = doc("Old text.");
    invoke.mockImplementation(fakeBackend({ get_ticket: () => detail({ description_json: body }), list_epics: () => [] }));
    renderTicket();
    await screen.findByText("Old text.");
    await user.keyboard("e");
    await user.click(await screen.findByRole("textbox", { name: "Description" }));
    await user.keyboard(" Draft.");
    body = doc("New text from the CLI.");
    applyDataChanged({ tickets: [{ ticket_id: "t1", actor: "cli", at: Date.now() }], other: false });
    await user.click(await screen.findByRole("button", { name: "Reload" }));
    expect(await screen.findByText("New text from the CLI.")).toBeTruthy();
    expect(screen.queryByText(/Draft\./)).toBeNull();
  });

  it("cancels with or without a reason, and edits the reason later", async () => {
    const user = userEvent.setup();
    let t = ticket({ id: "t1", key: "PG-44", title: "Wire bubble detection" });
    invoke.mockImplementation(
      fakeBackend({
        get_ticket: () => detail({ ticket: t }),
        list_epics: () => [],
        move_ticket: (args) => {
          const m = args.input as { status: string; reason?: string };
          t = { ...t, status: m.status as typeof t.status, cancel_reason: m.reason ?? null };
          return t;
        },
        update_ticket: (args) => {
          const p = args.patch as { cancel_reason?: string | null };
          t = { ...t, cancel_reason: p.cancel_reason ?? null };
          return t;
        },
      }),
    );
    renderTicket();
    // Cancel with the reason box left empty: it is optional.
    await user.selectOptions(await screen.findByLabelText("Status"), "cancelled");
    const confirm = await screen.findByRole("button", { name: "Cancel task" });
    expect((confirm as HTMLButtonElement).disabled).toBe(false);
    await user.click(confirm);
    expect(invoke).toHaveBeenCalledWith("move_ticket", { input: { id: "t1", status: "cancelled", reason: undefined } });
    expect(await screen.findByText("No reason given")).toBeTruthy();

    // Add a reason afterwards.
    await user.click(screen.getByRole("button", { name: "Edit the cancel reason" }));
    await user.type(await screen.findByLabelText("Reason (optional)"), "Replaced by PG-45");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(invoke).toHaveBeenCalledWith("update_ticket", { id: "t1", patch: { cancel_reason: "Replaced by PG-45" } });
    expect(await screen.findByText("Replaced by PG-45")).toBeTruthy();

    // Emptying the box clears it.
    await user.click(screen.getByRole("button", { name: "Edit the cancel reason" }));
    await user.clear(await screen.findByLabelText("Reason (optional)"));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(invoke).toHaveBeenCalledWith("update_ticket", { id: "t1", patch: { cancel_reason: null } });
    expect(await screen.findByText("No reason given")).toBeTruthy();
  });
});
