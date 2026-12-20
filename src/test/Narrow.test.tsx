import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

// A 420 px window: narrow and medium queries both match.
const realMatchMedia = window.matchMedia;
beforeAll(() => {
  window.matchMedia = ((query: string) => ({
    matches: query.includes("max-width"),
    media: query,
    onchange: null,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  })) as unknown as typeof window.matchMedia;
});
afterAll(() => {
  window.matchMedia = realMatchMedia;
});

const { default: App } = await import("../App");
const { BoardScreen } = await import("../screens/BoardScreen");
const { queryClient } = await import("../store/queries");
const { useNav } = await import("../store/nav");
const { useUi } = await import("../store/ui");

const tickets = [
  ticket({ id: "a", key: "PG-1", title: "Wire bubble detection", status: "in_progress", position: 1024 }),
  ticket({ id: "b", key: "PG-2", title: "Export reader pages", status: "todo", position: 1024 }),
];

describe("narrow window", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
    useNav.setState({ route: { name: "today" } });
    useUi.setState({ settingsTab: null, drawerOpen: false, accountOpen: false });
  });

  it("shows one board column, picked with the status pills, and follows a moved card", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: () => tickets,
        move_ticket: () => ticket({ id: "b", key: "PG-2", status: "in_progress" }),
      }),
    );
    render(
      <QueryClientProvider client={queryClient}>
        <BoardScreen />
      </QueryClientProvider>,
    );
    await screen.findByRole("article", { name: /PG-2/ });
    expect(screen.getByRole("region", { name: "Ready" }).textContent).toContain("PG-2");
    expect(screen.queryByRole("region", { name: "In progress" })).toBeNull();

    const pills = screen.getByRole("group", { name: "Column" });
    await user.click(within(pills).getByRole("button", { name: /In progress/ }));
    expect(screen.getByRole("region", { name: "In progress" }).textContent).toContain("PG-1");

    await user.click(within(pills).getByRole("button", { name: /Ready/ }));
    (await screen.findByRole("article", { name: /PG-2/ })).focus();
    await user.keyboard("{Alt>}{ArrowRight}{/Alt}");
    await waitFor(() =>
      expect(within(pills).getByRole("button", { name: /In progress/ }).getAttribute("aria-pressed")).toBe("true"),
    );
  });

  it("opens the sidebar as a drawer from the menu button or Ctrl+\\", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({}));
    render(
      <QueryClientProvider client={queryClient}>
        <App />
      </QueryClientProvider>,
    );
    await user.click(await screen.findByRole("button", { name: "Menu" }));
    const drawer = screen.getByRole("dialog", { name: "Workspace" });
    await waitFor(() => expect(drawer.contains(document.activeElement)).toBe(true));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Workspace" })).toBeNull();

    await user.keyboard("{Control>}\\{/Control}");
    const again = screen.getByRole("dialog", { name: "Workspace" });
    // Picking a place closes it.
    await user.click(within(again).getByRole("button", { name: /Parking lot/ }));
    expect(screen.getByRole("heading", { level: 1, name: "Parking lot" })).toBeTruthy();
    expect(screen.queryByRole("dialog", { name: "Workspace" })).toBeNull();
  });

  it("picks the Settings section from a dropdown", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ recent_activity: () => [], agent_setups: () => [] }));
    render(
      <QueryClientProvider client={queryClient}>
        <App />
      </QueryClientProvider>,
    );
    useUi.getState().openSettings("general");
    const section = await screen.findByLabelText("Settings section");
    expect(screen.queryByRole("tablist")).toBeNull();
    await user.selectOptions(section, "agents");
    expect(await screen.findByRole("heading", { name: "Agents" })).toBeTruthy();
  });
});
