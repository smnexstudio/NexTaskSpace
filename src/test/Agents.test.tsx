import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeBackend, settings } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
  convertFileSrc: (p: string) => p,
}));

const { AgentsTab } = await import("../screens/AgentsTab");
const { queryClient } = await import("../store/queries");

function renderTab() {
  return render(
    <QueryClientProvider client={queryClient}>
      <AgentsTab />
    </QueryClientProvider>,
  );
}

const setup = (id: string, name: string, over = {}) => ({
  id,
  name,
  agent: name,
  command: `ntscli-task skill init --for ${id}`,
  file: ".claude/skills/nextaskspace/SKILL.md",
  shared: false,
  next: `Start ${name} in the project folder and ask about your tasks.`,
  text: `---\nname: nextaskspace\n---\nUse ntscli-task as ${name}.`,
  ...over,
});

const setups = [
  setup("claude", "Claude Code"),
  setup("codex", "Codex", { agent: "Codex", file: "AGENTS.md", shared: true }),
  setup("cursor", "Cursor", { file: ".cursor/rules/nextaskspace.mdc" }),
  setup("other", "Another agent", {
    agent: "Agent",
    command: "ntscli-task skill show",
    file: "",
    next: "Paste what it prints into the agent's instructions file, such as AGENTS.md.",
  }),
];

const activity = (over = {}) => ({
  id: "a1",
  ts: Date.now(),
  actor: "agent:Claude",
  action: "update",
  entity: "ticket",
  entity_id: "t1",
  summary: "moved PG-1 to Review",
  ticket_key: "PG-1",
  can_undo: true,
  undone_at: null,
  ...over,
});

describe("Settings › Agents", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
  });

  it("shows how to install the skill in a project, with no server or token", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ recent_activity: () => [], agent_setups: () => setups }));
    renderTab();
    expect(await screen.findByRole("heading", { name: "Set up Claude Code" })).toBeTruthy();
    expect(screen.getByText("ntscli-task skill init --for claude")).toBeTruthy();
    expect(screen.getByText("Writes .claude/skills/nextaskspace/SKILL.md.")).toBeTruthy();
    expect(screen.queryByText(/token/i)).toBeNull();
    expect(screen.queryByText(/port/i)).toBeNull();
    await user.click(screen.getByText("What the skill tells the agent"));
    expect(await screen.findByText(/Use ntscli-task as Claude Code/)).toBeTruthy();
  });

  it("sets up other agents in the file each one reads", async () => {
    const user = userEvent.setup();
    invoke.mockImplementation(fakeBackend({ recent_activity: () => [], agent_setups: () => setups }));
    renderTab();
    await screen.findByRole("heading", { name: "Set up Claude Code" });
    const pick = screen.getByLabelText("Agent") as HTMLSelectElement;
    expect([...pick.options].map((o) => o.textContent)).toEqual(["Claude Code", "Codex", "Cursor", "Another agent"]);
    await user.selectOptions(pick, "codex");
    expect(screen.getByRole("heading", { name: "Set up Codex" })).toBeTruthy();
    expect(screen.getByText("ntscli-task skill init --for codex")).toBeTruthy();
    expect(screen.getByText("Adds a NexTaskSpace section to AGENTS.md and keeps the rest of the file.")).toBeTruthy();
    expect(screen.getByText("Start Codex in the project folder and ask about your tasks.")).toBeTruthy();
    await user.selectOptions(pick, "other");
    expect(screen.getByRole("heading", { name: "Set up an agent" })).toBeTruthy();
    expect(screen.getByText("ntscli-task skill show")).toBeTruthy();
    expect(screen.getByText(/Its changes show as "Agent"/)).toBeTruthy();
  });

  it("switches agents to read only", async () => {
    const user = userEvent.setup();
    let current = settings;
    invoke.mockImplementation(
      fakeBackend({
        recent_activity: () => [],
        agent_setups: () => setups,
        get_settings: () => current,
        update_settings: (args) => {
          current = { ...current, ...(args.patch as object) };
          return current;
        },
      }),
    );
    renderTab();
    const sw = await screen.findByRole("switch", { name: "Agents can change tasks" });
    expect(sw.getAttribute("aria-checked")).toBe("true");
    await user.click(sw);
    expect(invoke).toHaveBeenCalledWith("update_settings", { patch: { agents_can_change: false } });
    await waitFor(() => expect(sw.getAttribute("aria-checked")).toBe("false"));
  });

  it("lists agent changes and undoes one", async () => {
    const user = userEvent.setup();
    let undone = false;
    invoke.mockImplementation(
      fakeBackend({
        agent_setups: () => setups,
        recent_activity: () => [activity(undone ? { can_undo: false, undone_at: Date.now() } : {})],
        undo_activity: () => {
          undone = true;
        },
      }),
    );
    renderTab();
    const card = (await screen.findByRole("heading", { name: "Agent activity" })).closest("section") as HTMLElement;
    expect(await within(card).findByText("Claude")).toBeTruthy();
    expect(invoke).toHaveBeenCalledWith("recent_activity", { limit: 10, agentsOnly: true });
    await user.click(within(card).getByRole("button", { name: "Undo: Claude moved PG-1 to Review" }));
    expect(invoke).toHaveBeenCalledWith("undo_activity", { id: "a1" });
  });
});
