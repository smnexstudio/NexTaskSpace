// Sticky notes panel, the note card and the "+" colour picker.
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Note } from "../bindings/Note";
import { fakeBackend } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { NotesScreen } = await import("../notes/NotesScreen");
const { ColorSwatches } = await import("../components/ColorSwatches");
const { queryClient } = await import("../store/queries");

const note = (over: Partial<Note> = {}): Note => ({
  id: "n1",
  title: "Errands",
  kind: "checklist",
  body: "",
  items: [
    { text: "Push branch", done: false },
    { text: "Back up", done: false },
  ],
  color: "#D9F0DF",
  pinned: false,
  visible: true,
  archived_at: null,
  created_at: 0,
  updated_at: 0,
  ...over,
});

function renderWith(node: React.ReactNode) {
  return render(<QueryClientProvider client={queryClient}>{node}</QueryClientProvider>);
}

describe("sticky notes", () => {
  afterEach(() => cleanup());
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("blocks a sixth note and offers to archive the oldest", async () => {
    const five = [1, 2, 3, 4, 5].map((i) => note({ id: `n${i}`, title: `Note ${i}`, updated_at: i }));
    invoke.mockImplementation(fakeBackend({ list_notes: () => [...five, note({ id: "old", title: "Old one", archived_at: 5 })] }));
    renderWith(<NotesScreen />);
    expect(await screen.findByText("5 of 5 used")).toBeTruthy();
    expect((screen.getByRole("button", { name: "New note" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/Archive or delete one to add another/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Restore" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("adds a new note to the panel, hidden, ready to type in", async () => {
    const user = userEvent.setup();
    let list: Note[] = [];
    const made = note({ id: "new1", title: "", kind: "text", items: [], visible: false });
    invoke.mockImplementation(
      fakeBackend({
        list_notes: () => list,
        create_note: () => {
          list = [made];
          return made;
        },
      }),
    );
    renderWith(<NotesScreen />);
    await user.click(await screen.findByRole("button", { name: "New note" }));
    const title = await screen.findByRole("textbox", { name: "Note title" });
    await waitFor(() => expect(document.activeElement).toBe(title));
    expect(screen.getAllByText("Hidden").length).toBeGreaterThan(0);
    expect(screen.queryByText("On desktop")).toBeNull();
    expect(screen.getByRole("button", { name: "Show note on the desktop" })).toBeTruthy();
  });

  it("ticks a checklist item, sinks it and saves", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ list_notes: () => [note()], update_note: () => note() }));
    renderWith(<NotesScreen />);
    const card = await screen.findByRole("group", { name: "Errands" });
    await user.click(within(card).getByRole("checkbox", { name: "Done: Push branch" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("update_note", {
        id: "n1",
        patch: {
          items: [
            { text: "Back up", done: false },
            { text: "Push branch", done: true },
          ],
        },
      }),
    );
  });

  it("switches type and deletes from the options sheet", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ list_notes: () => [note()], update_note: () => note(), delete_note: () => null }));
    renderWith(<NotesScreen />);
    const card = await screen.findByRole("group", { name: "Errands" });
    await user.click(within(card).getByRole("button", { name: "Note options" }));
    const sheet = within(card).getByRole("region", { name: "Note options" });
    // Inbox tickets are no longer made from notes.
    expect(within(sheet).queryByText(/Inbox/)).toBeNull();
    expect(document.activeElement).toBe(within(sheet).getByRole("radio", { name: "Text" }));
    await user.click(within(sheet).getByRole("radio", { name: "Text" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("update_note", { id: "n1", patch: { kind: "text" } }));

    // Delete asks in place; Keep backs out.
    await user.click(within(sheet).getByRole("button", { name: /Delete/ }));
    await user.click(within(sheet).getByRole("button", { name: "Keep" }));
    expect(invoke).not.toHaveBeenCalledWith("delete_note", expect.anything());
    await user.click(within(sheet).getByRole("button", { name: /Delete/ }));
    await user.click(within(sheet).getByRole("button", { name: "Delete this note" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("delete_note", { id: "n1" }));
  });

  it("closes the options sheet with Escape", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ list_notes: () => [note()] }));
    renderWith(<NotesScreen />);
    const card = await screen.findByRole("group", { name: "Errands" });
    await user.click(within(card).getByRole("button", { name: "Note options" }));
    expect(within(card).getByRole("region", { name: "Note options" })).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(within(card).queryByRole("region", { name: "Note options" })).toBeNull();
  });

  it("picks any colour with the + swatch", () => {
    const onChange = vi.fn();
    render(<ColorSwatches name="c" colors={["#4B4FD8"]} value="#4B4FD8" onChange={onChange} />);
    fireEvent.click(screen.getByLabelText("Pick any colour"));
    fireEvent.change(screen.getByLabelText("Hex"), { target: { value: "#12ab34" } });
    fireEvent.click(screen.getByRole("button", { name: "Use colour" }));
    expect(onChange).toHaveBeenCalledWith("#12AB34");
  });
});
