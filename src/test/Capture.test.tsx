import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, project, settings, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
  convertFileSrc: (p: string) => p,
}));

const { CaptureApp } = await import("../capture/CaptureApp");
const { InboxScreen, ParkingScreen } = await import("../screens/TriageScreens");
const { ConfirmHost } = await import("../components/Dialog");
const { queryClient } = await import("../store/queries");

const pg = project();
const hc = project({ id: "p2", key: "HC", name: "HabitCycle", color: "#0F6E62" });

function wrap(ui: React.ReactNode) {
  return render(
    <QueryClientProvider client={queryClient}>
      {ui}
      <ConfirmHost />
    </QueryClientProvider>,
  );
}

describe("quick capture", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("defaults to the last used project and sends the picker's project", async () => {
    const user = userEvent.setup();
    const calls: Record<string, unknown>[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_projects: () => [pg, hc],
        get_settings: () => ({ ...settings, quick_capture_project_id: "p2" }),
        capture_ticket: (args) => {
          calls.push(args);
          return ticket({ key: "HC-7" });
        },
        close_capture: () => null,
      }),
    );
    wrap(<CaptureApp />);
    await waitFor(() =>
      expect((screen.getByRole("combobox", { name: "Project" }) as HTMLSelectElement).value).toBe("p2"),
    );
    await user.type(screen.getByRole("textbox", { name: "Capture a task" }), "Streak resets{Enter}");
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0]).toEqual({ text: "Streak resets", projectId: "p2" });
    expect(await screen.findByText("Captured HC-7 to Inbox")).toBeTruthy();
  });

  it("shows the project picked by a KEY: prefix", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ list_projects: () => [pg, hc] }));
    wrap(<CaptureApp />);
    await user.type(await screen.findByRole("textbox", { name: "Capture a task" }), "pg: Export PDF");
    expect(screen.queryByRole("combobox", { name: "Project" })).toBeNull();
    expect(screen.getByTitle("Set by the key you typed").textContent).toContain("Panelglass");
  });
});

describe("inbox and parking", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("triages with buttons and keys", async () => {
    const user = userEvent.setup();
    const moves: string[] = [];
    const patches: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: () => [
          ticket({ id: "a", key: "PG-1", title: "Try a cache", status: "inbox", created_at: 2 }),
          ticket({ id: "b", key: "PG-2", title: "Slow test", status: "inbox", created_at: 1 }),
        ],
        move_ticket: (args) => {
          const i = args.input as { id: string; status: string };
          moves.push(`${i.id}:${i.status}`);
          return ticket();
        },
        update_ticket: (args) => {
          patches.push(args.patch);
          return ticket();
        },
      }),
    );
    wrap(<InboxScreen />);
    await user.click(await screen.findByRole("button", { name: "Move PG-2 to Backlog" }));
    screen.getByRole("listitem", { name: "PG-1 Try a cache" }).focus();
    await user.keyboard("r");
    await user.click(screen.getByRole("button", { name: "Park PG-1" }));
    expect(moves).toEqual(["b:backlog", "a:todo"]);
    expect(patches).toEqual([{ parked: true }]);
  });

  it("unparks from the parking lot", async () => {
    const user = userEvent.setup();
    const patches: unknown[] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_tickets: (args) => {
          expect((args.filter as { parked: boolean }).parked).toBe(true);
          return [ticket({ id: "a", key: "PG-1", parked: true })];
        },
        update_ticket: (args) => {
          patches.push(args.patch);
          return ticket();
        },
      }),
    );
    wrap(<ParkingScreen />);
    await user.click(await screen.findByRole("button", { name: "Unpark PG-1" }));
    expect(patches).toEqual([{ parked: false }]);
  });
});
