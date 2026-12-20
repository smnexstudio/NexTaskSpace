import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, project, ticket } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
}));

const { LabelManager } = await import("../components/LabelManager");
const { LabelChips } = await import("../components/LabelChip");
const { ConfirmHost } = await import("../components/Dialog");
const { queryClient } = await import("../store/queries");

const ui = { id: "l1", project_id: "p1", name: "ui", color: "#0F6E62" };

describe("labels", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("renames, recolours, deletes and adds labels of one project", async () => {
    const calls: [string, unknown][] = [];
    invoke.mockImplementation(
      fakeBackend({
        list_projects: () => [project()],
        project_labels: () => [{ label: ui, tickets: 2 }],
        update_label: (a?: Record<string, unknown>) => {
          calls.push(["update", a]);
          return ui;
        },
        delete_label: (a?: Record<string, unknown>) => {
          calls.push(["delete", a]);
        },
        create_label: (a?: Record<string, unknown>) => {
          calls.push(["create", a]);
          return { ...ui, id: "l2", name: "api" };
        },
      }),
    );
    render(
      <QueryClientProvider client={queryClient}>
        <LabelManager projectId="p1" onClose={() => {}} />
        <ConfirmHost />
      </QueryClientProvider>,
    );
    const name = await screen.findByLabelText("Name of ui");
    await userEvent.clear(name);
    await userEvent.type(name, "frontend{Enter}");
    await waitFor(() => expect(calls).toContainEqual(["update", { id: "l1", name: "frontend", color: undefined }]));

    // Only the eight palette colours, no custom picker.
    const colours = screen.getByRole("radiogroup", { name: "Colour of ui" });
    expect(colours.querySelectorAll("input[type=radio]").length).toBe(8);
    expect(colours.querySelector("input[type=color]")).toBeNull();
    await userEvent.click(screen.getAllByLabelText("#7A3FB0")[0]);
    await waitFor(() => expect(calls).toContainEqual(["update", { id: "l1", name: undefined, color: "#7A3FB0" }]));

    await userEvent.click(screen.getByRole("button", { name: "Delete ui" }));
    expect(await screen.findByText(/comes off 2 tasks/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Delete label" }));
    await waitFor(() => expect(calls).toContainEqual(["delete", { id: "l1" }]));

    await userEvent.type(screen.getByLabelText("New label name"), "api");
    await userEvent.click(screen.getByRole("button", { name: "Add label" }));
    await waitFor(() => expect(calls.some(([k, a]) => k === "create" && (a as { projectId: string }).projectId === "p1")).toBe(true));
  }, 15_000);

  it("shows coloured chips and +N past three", () => {
    const labels = ["a", "b", "c", "d"].map((n, i) => ({ id: n, project_id: "p1", name: n, color: "#4B4FD8", i }));
    render(<LabelChips labels={labels} />);
    expect(screen.getByText("+1")).toBeTruthy();
    const chip = screen.getByText("a");
    expect(chip.getAttribute("style")).toContain("--label: #4B4FD8");
    expect(ticket().labels).toEqual([]);
  });
});
