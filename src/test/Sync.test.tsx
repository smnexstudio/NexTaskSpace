// Settings › Sync: turning it on, the device list, adding a device with a
// code, and joining one.
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SyncStatus } from "../bindings/SyncStatus";
import { fakeBackend } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { SyncTab } = await import("../screens/SyncTab");
const { Toasts } = await import("../components/Toasts");
const { useToasts } = await import("../store/toast");
const { queryClient } = await import("../store/queries");

const off: SyncStatus = {
  enabled: false,
  device_name: "STUDIO-DESK",
  devices: [],
  nearby: [],
  pairing: null,
  paired_with: null,
  last: null,
  error: null,
  syncing: false,
  port: null,
  fixed_port: null,
  addresses: [],
};

const now = Date.now();
const on: SyncStatus = {
  ...off,
  enabled: true,
  devices: [
    { id: "d1", name: "TRAVEL-LAPTOP", own_name: "TRAVEL-LAPTOP", renamed: false, platform: "windows", online: true, paired_at: now, last_sync_at: now - 120_000, address: null, problem: null, clock_off_ms: null },
    { id: "d2", name: "OFFICE-PC", own_name: "OFFICE-PC", renamed: false, platform: "linux", online: false, paired_at: now, last_sync_at: null, address: null, problem: null, clock_off_ms: null },
  ],
  last: { at: now, device: "TRAVEL-LAPTOP", received: 14, sent: 3, files: 0, notes: ["WEB-52 is now WEB-53"], changes_at: now, changes_from: "TRAVEL-LAPTOP", changes: [], more: 0, clashes: [] },
  port: 23645,
  addresses: ["192.168.1.20:23645"],
};

function renderTab() {
  return render(
    <QueryClientProvider client={queryClient}>
      <SyncTab />
      <Toasts />
    </QueryClientProvider>,
  );
}

describe("sync settings", () => {
  afterEach(() => {
    cleanup();
    act(() => useToasts.setState({ toast: null }));
  });
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("is off by default and says no network is used; the switch turns it on", async () => {
    const user = userEvent.setup();
    let state = off;
    invoke.mockImplementation(
      fakeBackend({
        sync_status: () => state,
        sync_set_enabled: (a) => {
          state = a.on ? { ...on, devices: [], last: null } : off;
          return state;
        },
      }),
    );
    renderTab();
    const sw = await screen.findByRole("switch", { name: "Sync with my devices" });
    expect(sw.getAttribute("aria-checked")).toBe("false");
    expect(screen.getByText("Off. NexTaskSpace uses no network at all.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "+ Add a device" })).toBeNull();
    await user.click(sw);
    expect(invoke).toHaveBeenCalledWith("sync_set_enabled", { on: true });
    await screen.findByRole("button", { name: "+ Add a device" });
    expect(screen.getByText("STUDIO-DESK")).toBeTruthy();
    expect(screen.getByText(/No devices yet/)).toBeTruthy();
  });

  it("lists paired devices, the last sync, and removes a device after asking", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(
      fakeBackend({
        sync_status: () => on,
        sync_remove_device: () => ({ ...on, devices: on.devices.slice(0, 1) }),
      }),
    );
    renderTab();
    await screen.findByText("TRAVEL-LAPTOP", { selector: "div" });
    expect(screen.getByText("Windows · On this network · Synced 2m ago")).toBeTruthy();
    expect(screen.getByText("Linux · Not on this network · Not synced yet")).toBeTruthy();
    expect(screen.getByText(/14 changes in, 3 out · WEB-52 is now WEB-53/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "More actions for OFFICE-PC" }));
    await user.click(screen.getByRole("menuitem", { name: "Remove…" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/Nothing is deleted on either one/)).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    expect(invoke).toHaveBeenCalledWith("sync_remove_device", { deviceId: "d2" });
    await waitFor(() => expect(screen.queryByText("OFFICE-PC")).toBeNull());
  });

  it("Add a device shows a one-time code with a countdown, and cancels it on close", async () => {
    const user = userEvent.setup();
    let state: SyncStatus = on;
    invoke.mockImplementation(
      fakeBackend({
        sync_status: () => state,
        sync_start_pairing: () => {
          state = { ...on, pairing: { code: "4821 7730", expires_at: Date.now() + 292_000 } };
          return state;
        },
        sync_cancel_pairing: () => {
          state = on;
          return state;
        },
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: "+ Add a device" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText("4821 7730")).toBeTruthy();
    expect(within(dialog).getByText(/Works once, for the next 4:5\d/)).toBeTruthy();
    expect(within(dialog).getByText(/pick/).textContent).toContain("STUDIO-DESK");
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(invoke).toHaveBeenCalledWith("sync_cancel_pairing", undefined);
  });

  it("Join a device picks the computer showing a code and sends the code and choice", async () => {
    const user = userEvent.setup();
    const state: SyncStatus = {
      ...on,
      nearby: [
        { id: "n1", name: "LIVING-ROOM-PC", platform: "windows", pairing: false },
        { id: "n2", name: "NEW-LAPTOP", platform: "windows", pairing: true },
      ],
    };
    invoke.mockImplementation(
      fakeBackend({
        sync_status: () => state,
        sync_join: () => on,
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: "Join a device" }));
    const dialog = await screen.findByRole("dialog");
    const other = within(dialog).getByRole("radio", { name: /LIVING-ROOM-PC/ }) as HTMLInputElement;
    expect(other.disabled).toBe(true);
    expect((within(dialog).getByRole("radio", { name: /^NEW-LAPTOP/ }) as HTMLInputElement).checked).toBe(true);
    const join = within(dialog).getByRole("button", { name: "Join" }) as HTMLButtonElement;
    expect(join.disabled).toBe(true);
    await user.type(within(dialog).getByLabelText("Code"), "48217730");
    expect((within(dialog).getByLabelText("Code") as HTMLInputElement).value).toBe("4821 7730");
    await user.click(within(dialog).getByRole("radio", { name: /Use NEW-LAPTOP's data/ }));
    await user.click(within(dialog).getByRole("button", { name: "Back up and join" }));
    expect(invoke).toHaveBeenCalledWith("sync_join", { deviceId: "n2", code: "48217730", mode: "replace" });
    await screen.findByText("Paired with NEW-LAPTOP");
  });

  it("joins by address when the other computer isn't found", async () => {
    const user = userEvent.setup();
    const joined: SyncStatus = {
      ...on,
      devices: [...on.devices, { ...on.devices[0], id: "d3", name: "BACK-ROOM" }],
    };
    invoke.mockImplementation(
      fakeBackend({
        sync_status: () => on,
        sync_join_address: () => joined,
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: "Join a device" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Not listed? Connect by address" }));
    await user.type(within(dialog).getByLabelText("Address shown on the other computer"), "192.168.1.30:23645");
    await user.type(within(dialog).getByLabelText("Code"), "48217730");
    await user.click(within(dialog).getByRole("button", { name: "Join" }));
    expect(invoke).toHaveBeenCalledWith("sync_join_address", {
      address: "192.168.1.30:23645",
      code: "48217730",
      mode: "merge",
    });
    await screen.findByText("Paired with BACK-ROOM");
  });

  it("says why a device can't be reached, warns about its clock, and saves an address for it", async () => {
    const user = userEvent.setup();
    const state: SyncStatus = {
      ...on,
      devices: [
        on.devices[0],
        {
          ...on.devices[1],
          problem: "No answer. A firewall on it or on this computer may be blocking NexTaskSpace, or it is asleep.",
          clock_off_ms: 5 * 60_000,
        },
      ],
    };
    invoke.mockImplementation(fakeBackend({ sync_status: () => state, sync_set_address: () => state }));
    renderTab();
    expect(await screen.findByText(/A firewall on it or on this computer/)).toBeTruthy();
    expect(screen.getByText(/Its clock is 5 min ahead of this one/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "More actions for OFFICE-PC" }));
    await user.click(screen.getByRole("menuitem", { name: "Set address…" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Address"), "192.168.1.40:23645");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(invoke).toHaveBeenCalledWith("sync_set_address", { deviceId: "d2", address: "192.168.1.40:23645" });
  });

  it("lists what the last sync brought in, flags tasks changed on both devices, and opens them", async () => {
    const user = userEvent.setup();
    const { useNav } = await import("../store/nav");
    const { useUi } = await import("../store/ui");
    const task = { kind: "task", id: "t9", project_id: "p1", label: "WEB-12 · Fix the header", deleted: false };
    const state: SyncStatus = {
      ...on,
      last: {
        ...on.last!,
        changes: [task, { kind: "note", id: "n1", project_id: null, label: "Groceries", deleted: false }],
        more: 4,
        clashes: [{ task, fields: ["title", "description"] }],
      },
    };
    invoke.mockImplementation(fakeBackend({ sync_status: () => state }));
    act(() => useUi.getState().openSettings("sync"));
    renderTab();
    expect(await screen.findByText("What came in")).toBeTruthy();
    expect(screen.getByText("Groceries")).toBeTruthy();
    expect(screen.getByText("and 4 more")).toBeTruthy();
    expect(screen.getByText("(title, description)")).toBeTruthy();
    const clash = screen.getByText(/Changed on both devices/).closest("div") as HTMLElement;
    await user.click(within(clash).getByRole("button", { name: "WEB-12 · Fix the header" }));
    expect(useNav.getState().route).toEqual({ name: "ticket", id: "t9" });
    expect(useUi.getState().historyFor).toBe("t9");
    expect(useUi.getState().settingsTab).toBeNull();
    act(() => useUi.getState().setHistoryFor(null));
  });

  it("sets a fixed port and copies a diagnostics report", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    invoke.mockImplementation(
      fakeBackend({
        sync_status: () => on,
        sync_set_port: (a) => ({ ...on, fixed_port: a.port as number, port: a.port as number }),
        sync_diagnostics: () => "NexTaskSpace 1.0.0 sync report",
      }),
    );
    renderTab();
    expect(await screen.findByText("192.168.1.20:23645")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Fixed" }));
    const port = screen.getByLabelText("Port number") as HTMLInputElement;
    await user.clear(port);
    await user.type(port, "23650");
    await user.click(screen.getByRole("button", { name: "Use this port" }));
    expect(invoke).toHaveBeenCalledWith("sync_set_port", { port: 23650 });
    await user.click(screen.getByRole("button", { name: "Copy diagnostics" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("NexTaskSpace 1.0.0 sync report"));
  });

  it("renames this computer and a paired device, and shows the device's own name beside a given one", async () => {
    const user = userEvent.setup();
    let state: SyncStatus = on;
    invoke.mockImplementation(
      fakeBackend({
        sync_status: () => state,
        sync_set_device_name: (a) => {
          state = { ...state, device_name: String(a.name) };
          return state;
        },
        sync_rename_device: (a) => {
          state = {
            ...state,
            devices: state.devices.map((d) => (d.id === a.deviceId ? { ...d, name: String(a.name), renamed: true } : d)),
          };
          return state;
        },
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: "Rename this computer" }));
    let dialog = await screen.findByRole("dialog");
    const self = within(dialog).getByLabelText("Name") as HTMLInputElement;
    expect(self.value).toBe("STUDIO-DESK");
    await user.clear(self);
    await user.type(self, "Studio desk");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(invoke).toHaveBeenCalledWith("sync_set_device_name", { name: "Studio desk" });
    await screen.findByText("Studio desk");

    await user.click(screen.getByRole("button", { name: "More actions for OFFICE-PC" }));
    await user.click(screen.getByRole("menuitem", { name: "Rename…" }));
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/OFFICE-PC keeps its own name/)).toBeTruthy();
    await user.type(within(dialog).getByLabelText("Name"), "Fedora laptop");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(invoke).toHaveBeenCalledWith("sync_rename_device", { deviceId: "d2", name: "Fedora laptop" });
    expect(await screen.findByText("(OFFICE-PC)")).toBeTruthy();
    expect(screen.getByText("1 of 2 here")).toBeTruthy();
  });
});

describe("sync in the sidebar", () => {
  it("reads as one short line for each state", async () => {
    const { syncFootLine } = await import("../components/Sidebar");
    expect(syncFootLine({ ...on, syncing: true })).toEqual({ text: "Syncing…", tone: "busy" });
    expect(syncFootLine({ ...on, devices: [] }).text).toBe("Sync on · no devices yet");
    expect(syncFootLine({ ...on, error: "x" }).tone).toBe("warn");
  });

  it("with several devices, counts who is here and stays calm about devices that are away", async () => {
    const { syncFootLine, syncFootDetail } = await import("../components/Sidebar");
    const [laptop, office] = on.devices;
    const desk = { ...laptop, id: "d3", name: "DESK", online: false, last_sync_at: now - 3_600_000 };
    // One of three here: still green, with the count.
    expect(syncFootLine({ ...on, devices: [laptop, office, desk] })).toEqual({
      text: "Synced 2m ago · 1 of 3 here",
      tone: "on",
    });
    // All here: just the time.
    expect(syncFootLine({ ...on, devices: [laptop] }).text).toBe("Synced 2m ago");
    // None here: grey, not orange. Being away is normal.
    const allAway = [laptop, desk].map((d) => ({ ...d, online: false }));
    expect(syncFootLine({ ...on, devices: allAway })).toEqual({ text: "All away · synced 2m ago", tone: "off" });
    expect(syncFootLine({ ...on, devices: [allAway[0]] }).text).toBe("TRAVEL-LAPTOP is away · synced 2m ago");
    // A device that failed when tried is named; several are counted.
    const failed = { ...office, problem: "No answer." };
    expect(syncFootLine({ ...on, devices: [laptop, failed, desk] })).toEqual({ text: "Can't reach OFFICE-PC", tone: "warn" });
    const skewed = { ...desk, clock_off_ms: 300_000 };
    expect(syncFootLine({ ...on, devices: [laptop, failed, skewed] }).text).toBe("2 devices need a look");
    // The tooltip has a line per device.
    expect(syncFootDetail({ ...on, devices: [laptop, failed] })).toBe(
      "TRAVEL-LAPTOP: here, synced 2m ago\nOFFICE-PC: can't be reached, not synced yet",
    );
  });
});
