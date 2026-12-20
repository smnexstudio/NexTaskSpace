// The main window's own title bar: the demo folder chip, the window buttons,
// and the restore icon when maximized.
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

const win = {
  title: vi.fn(async () => "NexTaskSpace (NexTaskSpace-demo)"),
  isMaximized: vi.fn(async () => false),
  onResized: vi.fn(async () => () => {}),
  minimize: vi.fn(async () => {}),
  toggleMaximize: vi.fn(async () => {}),
  close: vi.fn(async () => {}),
};
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => win }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => null) }));

const { TitleBar, workspaceOf } = await import("../components/TitleBar");

describe("title bar", () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("reads the data folder from the window title", () => {
    expect(workspaceOf("NexTaskSpace (NexTaskSpace-demo)")).toBe("NexTaskSpace-demo");
    expect(workspaceOf("NexTaskSpace")).toBeNull();
    expect(workspaceOf(null)).toBeNull();
  });

  it("shows the name, the demo chip, and works the window buttons", async () => {
    const user = userEvent.setup();
    render(<TitleBar />);
    expect(screen.getByText("NexTaskSpace")).toBeTruthy();
    expect(await screen.findByText("NexTaskSpace-demo")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Minimize" }));
    expect(win.minimize).toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Maximize" }));
    expect(win.toggleMaximize).toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Close" }));
    expect(win.close).toHaveBeenCalled();
  });

  it("shows Restore while maximized and no chip for the usual data folder", async () => {
    win.isMaximized.mockResolvedValueOnce(true);
    win.title.mockResolvedValueOnce("NexTaskSpace");
    render(<TitleBar />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Restore" })).toBeTruthy());
    expect(screen.queryByText("NexTaskSpace-demo")).toBeNull();
  });
});
