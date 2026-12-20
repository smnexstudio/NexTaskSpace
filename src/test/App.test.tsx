import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppInfo } from "../bindings/AppInfo";
import type { Settings } from "../bindings/Settings";

const settings: Settings = {
  display_name: "John",
  onboarded: true,
  theme: "system",
  wip_limit: 3,
  active_project_cap: 3,
  daily_capacity_minutes: 300,
  today_focus_max: 3,
  minimize_to_tray: true,
  quick_capture_shortcut: "Ctrl+Alt+Space", note_shortcut: "Ctrl+Alt+N", shortcuts: {},
  quick_capture_project_id: null,
  agents_can_change: true,
  backup_dir: null,
  backup_interval_hours: 24,
  backup_retention: 10,
  backup_include_attachments: true,
  keep_original_images: false,
};

let current: Settings = settings;

const info: AppInfo = {
  name: "NexTaskSpace",
  version: "0.1.0",
  schema_version: 1,
  device_id: "0193-device",
  data_dir: "C:\data",
  log_dir: "C:\logs",
  sync_backend: "none",
  global_shortcuts: true,
};

const invoke = vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
  switch (cmd) {
    case "get_settings":
      return current;
    case "app_info":
      return info;
    case "update_settings":
      return { ...settings, ...(args?.patch as object) };
    case "list_projects":
    case "list_labels":
    case "list_tickets":
    case "search_tickets":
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

describe("app shell", () => {
  afterEach(cleanup);

  beforeEach(() => {
    current = settings;
    invoke.mockClear();
    useNav.setState({ route: { name: "today" } });
    useUi.setState({ settingsTab: null, accountOpen: false, shortcutsOpen: false, transfer: null });
  });

  it("opens on Today and navigates with the sidebar", async () => {
    const user = userEvent.setup();
    renderApp();
    expect(screen.getByRole("heading", { level: 1, name: "Today" })).toBeTruthy();

    const nav = screen.getByRole("navigation", { name: "Workspace" });
    await user.click(within(nav).getByRole("button", { name: /All projects/ }));
    expect(screen.getByRole("heading", { level: 1, name: "All projects" })).toBeTruthy();
    expect(within(nav).getByRole("button", { name: /All projects/ }).getAttribute("aria-current")).toBe("page");

    await user.click(within(nav).getByRole("button", { name: /Parking lot/ }));
    expect(screen.getByRole("heading", { level: 1, name: "Parking lot" })).toBeTruthy();
  });

  it("asks for the name on first run instead of guessing it", async () => {
    const user = userEvent.setup();
    current = { ...settings, display_name: "", onboarded: false };
    renderApp();
    const name = await screen.findByLabelText("Your name");
    expect((name as HTMLInputElement).value).toBe("");
    expect(screen.queryByRole("navigation", { name: "Workspace" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Get started" }));
    expect(screen.getByText(/Enter the name/)).toBeTruthy();
    expect(invoke).not.toHaveBeenCalledWith("update_settings", expect.anything());
    await user.type(name, "Sam");
    await user.click(screen.getByRole("button", { name: "Get started" }));
    expect(invoke).toHaveBeenCalledWith("update_settings", {
      patch: {
        display_name: "Sam",
        active_project_cap: 3,
        wip_limit: 3,
        daily_capacity_minutes: 300,
        onboarded: true,
      },
    });
    expect(await screen.findByRole("navigation", { name: "Workspace" })).toBeTruthy();
  });

  it("shows the display name from settings", async () => {
    renderApp();
    expect(await screen.findByText("John")).toBeTruthy();
  });

  it("shows storage and about info on Settings › General", async () => {
    const user = userEvent.setup();
    renderApp();
    const nav = screen.getByRole("navigation", { name: "Workspace" });
    await user.click(await within(nav).findByRole("button", { name: /John/ }));
    await user.click(screen.getByRole("menuitem", { name: "Settings" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(within(dialog).getByRole("tab", { name: "General" }).getAttribute("aria-selected")).toBe("true");
    expect(await screen.findByText("0193-device")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Storage" })).toBeTruthy();
    expect(screen.queryByText(/cloud/i)).toBeNull();
    expect(screen.queryByRole("radio", { name: "Cloud" })).toBeNull();
  });

  it("saves the display name through update_settings", async () => {
    const user = userEvent.setup();
    useUi.setState({ settingsTab: "general" });
    renderApp();
    const input = await screen.findByLabelText("Display name");
    await user.clear(input);
    await user.type(input, "Sam");
    await user.click(screen.getByRole("button", { name: "Save name" }));
    expect(invoke).toHaveBeenCalledWith("update_settings", { patch: { display_name: "Sam" } });
  });

  it("switches the theme and marks the document", async () => {
    const user = userEvent.setup();
    useUi.setState({ settingsTab: "general" });
    renderApp();
    await user.click(await screen.findByRole("button", { name: "Dark" }));
    expect(invoke).toHaveBeenCalledWith("update_settings", { patch: { theme: "dark" } });
    await vi.waitFor(() => expect(document.documentElement.dataset.theme).toBe("dark"));
  });

  it("keeps settings out of the sidebar and the search box in the top bar", async () => {
    renderApp();
    const nav = screen.getByRole("navigation", { name: "Workspace" });
    await within(nav).findByRole("button", { name: /John/ });
    expect(within(nav).queryByRole("button", { name: /^Settings$/ })).toBeNull();
    expect(within(nav).queryByRole("button", { name: /Backup and data/ })).toBeNull();
    expect(within(nav).queryByRole("button", { name: /Search or capture/ })).toBeNull();
    expect(within(nav).queryByText(/limit/)).toBeNull();
    expect(screen.getByRole("button", { name: "Search tasks and ideas" })).toBeTruthy();
  });

  it("opens the account menu with the keyboard and moves through it", async () => {
    const user = userEvent.setup();
    renderApp();
    await screen.findByRole("heading", { name: "Today" });
    await user.keyboard("{Control>}{Shift>}a{/Shift}{/Control}");
    const menu = await screen.findByRole("menu", { name: "Account" });
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((i) => i.textContent)).toEqual([
      "Settings",
      "Backup and data",
      "Sync",
      "Agents",
      "Command line (ntscli-task)",
      "Keyboard shortcuts",
    ]);
    // Shortcuts live in tooltips, not as chips in the menu.
    expect(items[1].getAttribute("title")).toBe("Backup and data");
    expect(document.activeElement).toBe(items[0]);
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(document.activeElement).toBe(items[2]);
    await user.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(within(dialog).getByRole("tab", { name: /Sync/ }).getAttribute("aria-selected")).toBe("true");
    expect(screen.queryByRole("menu", { name: "Account" })).toBeNull();
  });

  it("closes the account menu with Escape and gives focus back", async () => {
    const user = userEvent.setup();
    renderApp();
    const button = await screen.findByRole("button", { name: /John/ });
    await user.click(button);
    expect(screen.getByRole("menu", { name: "Account" })).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu", { name: "Account" })).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("opens Settings with Ctrl , and switches tabs with Ctrl Page Down", async () => {
    const user = userEvent.setup();
    renderApp();
    await screen.findByRole("heading", { name: "Today" });
    await user.keyboard("{Control>},{/Control}");
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    expect(within(dialog).getByRole("tab", { name: "General" }).getAttribute("aria-selected")).toBe("true");
    await user.keyboard("{Control>}{PageDown}{/Control}");
    expect(within(dialog).getByRole("tab", { name: "Backup and data" }).getAttribute("aria-selected")).toBe("true");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Settings" })).toBeNull();
  });

  it("opens the shortcuts list with ?", async () => {
    const user = userEvent.setup();
    useNav.setState({ route: { name: "today" } });
    renderApp();
    await screen.findByRole("heading", { name: "Today" });
    await user.keyboard("?");
    const dialog = await screen.findByRole("dialog", { name: "Keyboard shortcuts" });
    expect(within(dialog).getByText("Quick capture, from any app")).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Keyboard shortcuts" })).toBeNull();
  });
});
