// When the backend fails to load data: the person is told, can try again,
// and the notice goes away once loading works.
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, project } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { useToasts } = await import("../store/toast");
const { Toasts } = await import("../components/Toasts");
const { queryClient, useProjects } = await import("../store/queries");
const { CaptureApp } = await import("../capture/CaptureApp");

function renderWith(node: React.ReactNode) {
  return render(<QueryClientProvider client={queryClient}>{node}</QueryClientProvider>);
}

const broken = () => {
  throw { code: "internal", message: "Disk is gone" };
};

function ProjectCount() {
  const q = useProjects();
  return <p>{q.data ? `${q.data.length} projects` : "none"}</p>;
}

describe("load errors", () => {
  afterEach(() => {
    cleanup();
    act(() => useToasts.setState({ toast: null }));
  });
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("says the data couldn't load, and Try again reloads it and clears the notice", async () => {
    let failing = true;
    invoke.mockImplementation(fakeBackend({ list_projects: () => (failing ? broken() : [project()]) }));
    renderWith(
      <>
        <ProjectCount />
        <Toasts />
      </>,
    );
    await screen.findByText("Couldn't load your data");
    expect(screen.getByText("Disk is gone")).toBeTruthy();
    expect(screen.getByText("none")).toBeTruthy();

    failing = false;
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    await screen.findByText("1 projects");
    await waitFor(() => expect(screen.queryByText("Couldn't load your data")).toBeNull());
  });

  it("reloads what failed as soon as another load works", async () => {
    let failing = true;
    invoke.mockImplementation(fakeBackend({ list_projects: () => (failing ? broken() : [project()]) }));
    renderWith(
      <>
        <ProjectCount />
        <Toasts />
      </>,
    );
    await screen.findByText("Couldn't load your data");
    failing = false;
    // Any later load that works brings the failed one back.
    await act(() => queryClient.fetchQuery({ queryKey: ["something-else"], queryFn: () => 1 }));
    await screen.findByText("1 projects");
    await waitFor(() => expect(useToasts.getState().toast).toBeNull());
  });

  it("the quick-capture window says its projects couldn't load instead of 'No projects yet'", async () => {
    invoke.mockImplementation(fakeBackend({ list_projects: broken }));
    renderWith(<CaptureApp />);
    expect(await screen.findByText("Projects couldn't load: Disk is gone")).toBeTruthy();
    expect(screen.getByRole("option", { name: "Projects couldn't load" })).toBeTruthy();
    expect(screen.queryByText("No projects yet")).toBeNull();
  });

  it("the quick-capture window shows the backend's message when a capture fails", async () => {
    invoke.mockImplementation(fakeBackend({ capture_ticket: () => broken() }));
    renderWith(<CaptureApp />);
    await userEvent.type(screen.getByLabelText("Capture a task"), "An idea{Enter}");
    expect(await screen.findByText("Disk is gone")).toBeTruthy();
  });
});
