import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Settings } from "../bindings/Settings";
import { eventCombo, normalize, refuse, resolve } from "../lib/shortcuts";

const base: Settings = {
  display_name: "John",
  onboarded: true,
  theme: "system",
  wip_limit: 3,
  active_project_cap: 3,
  daily_capacity_minutes: 300,
  today_focus_max: 3,
  minimize_to_tray: true,
  quick_capture_shortcut: "Ctrl+Alt+Space",
  note_shortcut: "Ctrl+Alt+N",
  shortcuts: {},
  quick_capture_project_id: null,
  agents_can_change: true,
  backup_dir: null,
  backup_interval_hours: 24,
  backup_retention: 10,
  backup_include_attachments: true,
  keep_original_images: false,
};

let current: Settings = base;
let appGlobal = true;

const invoke = vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
  switch (cmd) {
    case "get_settings":
      return current;
    case "update_settings":
      current = { ...current, ...(args?.patch as object) };
      return current;
    case "app_info":
      return { name: "NexTaskSpace", version: "1.0.0", schema_version: 1, device_id: "d", data_dir: "C:/d", log_dir: "C:/l", sync_backend: "none", global_shortcuts: appGlobal };
    case "list_projects":
    case "list_labels":
    case "list_tickets":
    case "search_tickets":
    case "list_notes":
      return [];
    case "counts":
      return { inbox: 0, parked: 0, in_progress: 0, active_projects: 0 };
    default:
      throw { code: "not_found", message: `unknown command ${cmd}` };
  }
});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { default: App } = await import("../App");
const { useNav } = await import("../store/nav");
const { useUi } = await import("../store/ui");

function renderApp() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <App />
    </QueryClientProvider>,
  );
}

describe("shortcut keys", () => {
  it("reads key presses the way they are stored", () => {
    const k = (init: Partial<KeyboardEvent>) =>
      eventCombo({ key: "", code: "", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...init });
    expect(k({ key: "B", code: "KeyB", ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+B");
    expect(k({ key: "?", code: "Slash", shiftKey: true })).toBe("?");
    expect(k({ key: ",", code: "Comma", ctrlKey: true })).toBe("Ctrl+,");
    expect(k({ key: "ArrowLeft", code: "ArrowLeft", altKey: true })).toBe("Alt+ArrowLeft");
    expect(k({ key: "1", code: "Digit1", altKey: true })).toBe("Alt+1");
    expect(k({ key: " ", code: "Space", ctrlKey: true, altKey: true })).toBe("Ctrl+Alt+Space");
    expect(k({ key: "Shift", code: "ShiftLeft", shiftKey: true })).toBeNull();
    expect(normalize("shift+ctrl+t")).toBe("Ctrl+Shift+T");
    expect(normalize("Ctrl+Alt+Space")).toBe("Ctrl+Alt+Space");
  });

  it("refuses keys that would break typing or other apps", () => {
    expect(refuse("palette", "K")).toMatch(/Ctrl or Alt/);
    expect(refuse("capture", "Shift+Q")).toMatch(/Ctrl or Alt/);
    expect(refuse("ticket.edit", "Escape")).toMatch(/Esc/);
    expect(refuse("newTask", "Ctrl+C")).toMatch(/copies/);
    expect(refuse("ticket.edit", "D")).toBeNull();
  });

  it("uses your keys over the defaults", () => {
    const keys = resolve({ ...base, shortcuts: { palette: "ctrl+p", "go.today": "" }, note_shortcut: "Ctrl+Alt+J" });
    expect(keys.palette).toBe("Ctrl+P");
    expect(keys["go.today"]).toBe("");
    expect(keys.note).toBe("Ctrl+Alt+J");
    expect(keys.newTask).toBe("Ctrl+N");
  });
});

describe("Settings › Keyboard shortcuts", () => {
  afterEach(cleanup);
  beforeEach(() => {
    current = base;
    appGlobal = true;
    invoke.mockClear();
    useNav.setState({ route: { name: "today" } });
    useUi.setState({ settingsTab: null, accountOpen: false, shortcutsOpen: false, paletteOpen: false, transfer: null });
  });

  async function openTab() {
    renderApp();
    await screen.findByText("John");
    useUi.getState().openSettings("keys");
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    return dialog;
  }

  it("opens read-only, then Edit, Change, press keys, Save changes", async () => {
    const user = userEvent.setup();
    const dialog = await openTab();
    expect(within(dialog).getByRole("tab", { name: "Keyboard shortcuts" }).getAttribute("aria-selected")).toBe("true");
    expect(within(dialog).queryByRole("button", { name: /^Change / })).toBeNull();
    expect(within(dialog).queryByRole("button", { name: "Save changes" })).toBeNull();

    await user.click(within(dialog).getByRole("button", { name: "Edit" }));
    const save = within(dialog).getByRole("button", { name: "Save changes" });
    expect((save as HTMLButtonElement).disabled).toBe(true);
    expect(within(dialog).getByText("No changes yet")).toBeTruthy();

    await user.click(within(dialog).getByRole("button", { name: "Change New task" }));
    expect(within(dialog).getByText("Selected. Press the new keys")).toBeTruthy();
    // A key that breaks typing is refused and recording goes on.
    fireEvent.keyDown(window, { key: "c", code: "KeyC", ctrlKey: true });
    expect(within(dialog).getByText(/Ctrl C copies/)).toBeTruthy();
    fireEvent.keyDown(window, { key: "T", code: "KeyT", ctrlKey: true, shiftKey: true });
    expect(within(dialog).getByText("1 change not saved")).toBeTruthy();
    expect(within(dialog).getByText("Changed from Ctrl N")).toBeTruthy();
    // The dialog is still open: the recorded keys didn't reach anything else.
    expect(useUi.getState().newTicket).toBeNull();

    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    expect(invoke).toHaveBeenCalledWith("update_settings", { patch: { shortcuts: { newTask: "Ctrl+Shift+T" } } });
    expect(await within(dialog).findByRole("button", { name: "Edit" })).toBeTruthy();

    // The new keys work, the old ones don't.
    useUi.getState().closeSettings();
    fireEvent.keyDown(window, { key: "n", code: "KeyN", ctrlKey: true });
    expect(useUi.getState().newTicket).toBeNull();
    fireEvent.keyDown(window, { key: "T", code: "KeyT", ctrlKey: true, shiftKey: true });
    expect(useUi.getState().newTicket).not.toBeNull();
  });

  it("blocks Save on a clash until you swap them", async () => {
    const user = userEvent.setup();
    const dialog = await openTab();
    await user.click(within(dialog).getByRole("button", { name: "Edit" }));
    await user.click(within(dialog).getByRole("button", { name: "Change New task" }));
    fireEvent.keyDown(window, { key: "N", code: "KeyN", ctrlKey: true, shiftKey: true });
    const alert = within(dialog).getByRole("alert");
    expect(alert.textContent).toMatch(/Ctrl Shift N is already “Send a thought to the Inbox”/);
    expect(within(dialog).getByText("Fix the clash to save")).toBeTruthy();
    expect((within(dialog).getByRole("button", { name: "Save changes" }) as HTMLButtonElement).disabled).toBe(true);

    await user.click(within(alert).getByRole("button", { name: "Swap them" }));
    expect(within(dialog).queryByRole("alert")).toBeNull();
    expect(within(dialog).getByText("2 changes not saved")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    expect(invoke).toHaveBeenCalledWith("update_settings", {
      patch: { shortcuts: { newTask: "Ctrl+Shift+N", toInbox: "Ctrl+N" } },
    });
  });

  it("Cancel throws edits away; Esc stops recording without closing", async () => {
    const user = userEvent.setup();
    const dialog = await openTab();
    await user.click(within(dialog).getByRole("button", { name: "Edit" }));
    await user.click(within(dialog).getByRole("button", { name: "Change Today" }));
    fireEvent.keyDown(window, { key: "Escape", code: "Escape" });
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeTruthy();
    expect(within(dialog).getByText("No changes yet")).toBeTruthy();

    await user.click(within(dialog).getByRole("button", { name: "Change Today" }));
    fireEvent.keyDown(window, { key: "Backspace", code: "Backspace" });
    expect(within(dialog).getByText("1 change not saved")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(within(dialog).getByRole("button", { name: "Edit" })).toBeTruthy();
    expect(invoke).not.toHaveBeenCalledWith("update_settings", expect.anything());
  });

  it("saves quick capture and New note to their own settings", async () => {
    const user = userEvent.setup();
    const dialog = await openTab();
    await user.click(within(dialog).getByRole("button", { name: "Edit" }));
    await user.click(within(dialog).getByRole("button", { name: "Change New note in the Notes panel, from any app" }));
    fireEvent.keyDown(window, { key: "j", code: "KeyJ", ctrlKey: true, altKey: true });
    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    expect(invoke).toHaveBeenCalledWith("update_settings", { patch: { shortcuts: {}, note_shortcut: "Ctrl+Alt+J" } });
  });

  it("on Wayland the two from-any-app shortcuts say they can't be used", async () => {
    appGlobal = false;
    const user = userEvent.setup();
    const dialog = await openTab();
    expect(await within(dialog).findByText(/These can't be used here/)).toBeTruthy();
    expect(within(dialog).getAllByText("Can't be used here")).toHaveLength(2);
    await user.click(within(dialog).getByRole("button", { name: "Edit" }));
    expect(within(dialog).queryByRole("button", { name: "Change Quick capture, from any app" })).toBeNull();
    expect(within(dialog).queryByRole("button", { name: "Change New note in the Notes panel, from any app" })).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Change New task" })).toBeTruthy();
  });

  it("the ? list shows your keys", async () => {
    current = { ...base, shortcuts: { palette: "Ctrl+P" } };
    renderApp();
    await screen.findByText("John");
    useUi.getState().openShortcuts();
    const dialog = await screen.findByRole("dialog", { name: "Keyboard shortcuts" });
    const row = within(dialog).getByText("Search, jump to a task or run a command").closest(".shortcut-row") as HTMLElement;
    expect(row.textContent).toContain("CtrlP");
    expect(within(dialog).getByRole("button", { name: "Change shortcuts" })).toBeTruthy();
  });
});
