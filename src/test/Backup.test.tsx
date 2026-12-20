import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BackupInfo } from "../bindings/BackupInfo";
import { fakeBackend } from "./mock";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
  convertFileSrc: (p: string) => p,
}));
const dialog = { open: vi.fn(), save: vi.fn() };
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: (...a: unknown[]) => dialog.open(...a),
  save: (...a: unknown[]) => dialog.save(...a),
}));

const { BackupTab } = await import("../screens/BackupTab");
const { rangeFor } = await import("../screens/ExportCard");
const { queryClient } = await import("../store/queries");

function backup(over: Partial<BackupInfo["manifest"]> = {}, path = "C:\b\NexTaskSpace-1.zip"): BackupInfo {
  return {
    file_name: path.split("\\").pop() ?? "",
    path,
    size: 2_400_000,
    manifest: {
      app: "NexTaskSpace",
      app_version: "1.0.0",
      schema_version: 1,
      device_id: "d",
      created_at: Date.now() - 3_600_000,
      kind: "auto",
      projects: 3,
      tickets: 120,
      attachments: 14,
      includes_attachments: true,
      encrypted: true,
      ...over,
    },
  };
}

const storage = {
  db_bytes: 1_800_000,
  attachments_bytes: 600_000,
  attachments_count: 14,
  backups_bytes: 2_400_000,
  backups_count: 1,
  backup_dir: "C:\Users\me\AppData\backups",
  last_backup_at: Date.now() - 3_600_000,
};

function renderTab() {
  return render(
    <QueryClientProvider client={queryClient}>
      <BackupTab />
    </QueryClientProvider>,
  );
}

describe("backup and data", () => {
  afterEach(cleanup);
  beforeEach(() => {
    queryClient.clear();
    invoke.mockReset();
    dialog.open.mockReset();
    dialog.save.mockReset();
  });

  it("backs up now and lists history", async () => {
    const user = userEvent.setup();
    let list = [backup()];
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => list,
        storage_info: () => storage,
        backup_now: () => {
          const b = backup({ kind: "manual", created_at: Date.now() }, "C:\b\NexTaskSpace-2.zip");
          list = [b, ...list];
          return b;
        },
      }),
    );
    renderTab();
    expect(await screen.findByText("Last backup 1h ago")).toBeTruthy();
    expect(screen.getByText("Automatic")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Back up now" }));
    await waitFor(() => expect(screen.getByText("Manual")).toBeTruthy());
    expect(screen.getByText("tasks and comments")).toBeTruthy();
  });

  it("previews then restores, and refuses a newer backup", async () => {
    const user = userEvent.setup();
    const restored: string[] = [];
    let problem: string | null = null;
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [backup()],
        storage_info: () => storage,
        preview_restore: (args) => ({
          backup: backup({}, String(args.path)),
          current_projects: 4,
          current_tickets: 131,
          problem,
          needs_key: false,
        }),
        restore_backup: (args) => {
          restored.push(String(args.path));
          return backup({ kind: "safety" }, "C:\b\NexTaskSpace-safety.zip");
        },
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: /^Restore backup from/ }));
    const dlg = await screen.findByRole("dialog");
    expect(dlg.textContent).toContain("3 projects, 120 tasks, 14 attachments");
    expect(dlg.textContent).toContain("4 projects, 131 tasks");
    await user.click(within(dlg).getByRole("button", { name: "Replace my data" }));
    await waitFor(() => expect(restored).toEqual(["C:\b\NexTaskSpace-1.zip"]));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    problem = "This backup is from a newer version of NexTaskSpace (2.0.0). Update the app first.";
    dialog.open.mockResolvedValue("D:\other.zip");
    await user.click(screen.getByRole("button", { name: "Choose file" }));
    const dlg2 = await screen.findByRole("dialog");
    expect(within(dlg2).getByRole("alert").textContent).toContain("newer version");
    expect(within(dlg2).getByRole("button", { name: "Replace my data" }).hasAttribute("disabled")).toBe(true);
  });

  it("asks for the backup key when this computer's key does not open a backup", async () => {
    const user = userEvent.setup();
    const asked: (string | null)[] = [];
    const restored: (string | null)[] = [];
    const KEY = "0123456789abcdef".repeat(4);
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [backup()],
        storage_info: () => storage,
        preview_restore: (args) => {
          asked.push((args.key as string | null) ?? null);
          const good = args.key === KEY;
          return {
            backup: backup({}, String(args.path)),
            current_projects: 0,
            current_tickets: 0,
            problem: good
              ? null
              : args.key
                ? "That key doesn't open this backup."
                : "This backup is encrypted with a key this computer doesn't have. Enter the backup key it was made with.",
            needs_key: !good,
          };
        },
        restore_backup: (args) => {
          restored.push((args.key as string | null) ?? null);
          return backup({ kind: "safety" }, "C:\\b\\NexTaskSpace-safety.zip");
        },
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: /^Restore backup from/ }));
    const dlg = await screen.findByRole("dialog");
    // No key yet: the reason shows, restoring is off, and a key can be typed.
    expect(within(dlg).getByRole("alert").textContent).toContain("encrypted with a key");
    expect(within(dlg).getByRole("button", { name: "Replace my data" }).hasAttribute("disabled")).toBe(true);
    const box = within(dlg).getByLabelText("Backup key");
    await user.type(box, "nope");
    await user.click(within(dlg).getByRole("button", { name: "Use key" }));
    await waitFor(() => expect(within(dlg).getByRole("alert").textContent).toContain("doesn't open"));
    await user.clear(box);
    await user.type(box, KEY);
    await user.click(within(dlg).getByRole("button", { name: "Use key" }));
    await waitFor(() =>
      expect(within(dlg).getByRole("button", { name: "Replace my data" }).hasAttribute("disabled")).toBe(false),
    );
    await user.click(within(dlg).getByRole("button", { name: "Replace my data" }));
    await waitFor(() => expect(restored).toEqual([KEY]));
    expect(asked).toEqual([null, "nope", KEY]);
  });

  it("shows and copies the backup key only when asked", async () => {
    const user = userEvent.setup();
    const KEY = "01234567-89abcdef-01234567-89abcdef-01234567-89abcdef-01234567-89abcdef";
    let asked = 0;
    const copied: string[] = [];
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: (t: string) => Promise.resolve(void copied.push(t)) },
      configurable: true,
    });
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [backup()],
        storage_info: () => storage,
        backup_key: () => {
          asked += 1;
          return KEY;
        },
      }),
    );
    renderTab();
    const card = await screen.findByRole("region", { name: "Backup key" });
    expect(asked).toBe(0);
    expect(card.textContent).not.toContain("89abcdef");
    // The list marks the encrypted backup.
    expect(await screen.findByText("Encrypted")).toBeTruthy();
    await user.click(within(card).getByRole("button", { name: "Show key" }));
    expect(await within(card).findByLabelText("Backup key")).toBeTruthy();
    expect(card.textContent).toContain(KEY);
    await user.click(within(card).getByRole("button", { name: "Copy key" }));
    await waitFor(() => expect(copied).toEqual([KEY]));
    await user.click(within(card).getByRole("button", { name: "Hide" }));
    expect(card.textContent).not.toContain("89abcdef");
  });

  it("exports with filters, showing the count first", async () => {
    const user = userEvent.setup();
    const calls: { options: Record<string, unknown>; path: string }[] = [];
    const previews: Record<string, unknown>[] = [];
    dialog.save.mockResolvedValue("C:\out.csv");
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [],
        storage_info: () => storage,
        export_preview: (args) => {
          previews.push(args.options as Record<string, unknown>);
          return { tickets: 18, projects: 2 };
        },
        export_data: (args) => {
          calls.push(args as { options: Record<string, unknown>; path: string });
          return 18;
        },
      }),
    );
    renderTab();
    const card = await screen.findByRole("region", { name: "Export" });
    // Defaults: all projects, any status, all time.
    expect(await within(card).findByText("18 tasks")).toBeTruthy();
    expect(previews[0]).toMatchObject({ format: "csv", status: "any", date_field: "all", descriptions: true, comments: true });
    expect(previews[0].from).toBeUndefined();
    expect(within(card).queryByText(/Created, changed or closed/)).toBeNull();

    await user.click(within(card).getByRole("radio", { name: "Done" }));
    await user.click(within(card).getByRole("radio", { name: "Last 30 days" }));
    expect(within(card).getByText("Done in the last 30 days")).toBeTruthy();
    await user.click(within(card).getByRole("checkbox", { name: /History/ }));
    await user.click(within(card).getByRole("button", { name: "Export…" }));
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0].path).toBe("C:\out.csv");
    expect(calls[0].options).toMatchObject({ format: "csv", status: "done", date_field: "done", history: true, images: false });
    expect(typeof calls[0].options.from).toBe("number");
    expect((calls[0].options.to as number) - (calls[0].options.from as number)).toBe(30 * 86_400_000);
    expect(dialog.save.mock.calls[0][0].defaultPath).toMatch(/\.csv$/);

    // Images make it a zip.
    await user.click(within(card).getByRole("checkbox", { name: /Images/ }));
    expect(within(card).getByRole("status").textContent).toContain("zip");
    await user.click(within(card).getByRole("button", { name: "Export…" }));
    await waitFor(() => expect(calls).toHaveLength(2));
    expect(dialog.save.mock.calls[1][0].defaultPath).toMatch(/\.zip$/);
  });

  it("works out date ranges in local time", () => {
    const DAY = 86_400_000;
    // Wednesday 9 Dec 2026, 15:00.
    const now = new Date(2026, 11, 9, 15);
    const today = new Date(2026, 11, 9).getTime();
    expect(rangeFor("all", "", "", "", now)).toEqual({});
    expect(rangeFor("day", "2026-12-01", "", "", now)).toEqual({ from: new Date(2026, 11, 1).getTime(), to: new Date(2026, 11, 2).getTime() });
    // A range typed backwards still works, and includes its last day.
    expect(rangeFor("range", "", "2026-12-07", "2026-12-01", now)).toEqual({ from: new Date(2026, 11, 1).getTime(), to: new Date(2026, 11, 8).getTime() });
    // Weeks start on Monday.
    expect(rangeFor("week", "", "", "", now).from).toBe(new Date(2026, 11, 7).getTime());
    expect(rangeFor("30d", "", "", "", now)).toEqual({ from: today - 29 * DAY, to: today + DAY });
  });

  it("imports only after the dry run, and Replace needs the name typed", async () => {
    const user = userEvent.setup();
    const applied: unknown[] = [];
    dialog.open.mockResolvedValue("C:\in\ws.json");
    const plan = (mode: string, projectId: string | null) => ({
      mode,
      project_id: projectId,
      schema_version: 6,
      exported_at: Date.now(),
      counts: [{ entity: "Tasks", new: 2, updated: 1, skipped: 4, removed: mode === "replace" ? 3 : 0 }],
      collisions: [],
      confirm_text: mode === "replace" ? (projectId ? "Pagewise" : "all projects") : null,
      file_projects: [{ id: "p1", key: "PG", name: "Pagewise" }],
      notes_skipped: 0,
      missing_images: 0,
      in_progress_after: 2,
      wip_limit: 3,
      backup: null,
    });
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [],
        storage_info: () => storage,
        plan_import: (a) => plan(a?.mode as string, (a?.projectId as string | null) ?? null),
        apply_import: (a) => {
          applied.push(a);
          return plan(a?.mode as string, null);
        },
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: "Import…" }));
    const dlg = await screen.findByRole("dialog");
    const table = await within(dlg).findByRole("table", { name: "What the import changes" });
    expect(within(table).getByText("Tasks")).toBeTruthy();
    expect(applied).toEqual([]);

    await user.click(within(dlg).getByRole("radio", { name: "Replace" }));
    await user.selectOptions(await within(dlg).findByLabelText("Replace"), "p1");
    const go = await within(dlg).findByRole("button", { name: "Back up and replace" });
    await within(dlg).findByText("Pagewise", { selector: "strong" });
    expect(go.hasAttribute("disabled")).toBe(true);
    await user.type(within(dlg).getByRole("textbox"), "Pagewise");
    await waitFor(() => expect(go.hasAttribute("disabled")).toBe(false));
    await user.click(go);
    await waitFor(() =>
      expect(applied).toEqual([
        { path: "C:\in\ws.json", mode: "replace", projectId: "p1", confirm: "Pagewise", passphrase: null },
      ]),
    );
  });

  it("locks an export only with a long enough passphrase typed twice", async () => {
    const user = userEvent.setup();
    const sent: { options: Record<string, unknown>; path: string }[] = [];
    dialog.save.mockResolvedValue("C:\out.zip");
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [],
        storage_info: () => storage,
        export_preview: () => ({ tickets: 5, projects: 1 }),
        export_data: (args) => {
          sent.push(args as { options: Record<string, unknown>; path: string });
          return 5;
        },
      }),
    );
    renderTab();
    const card = await screen.findByRole("region", { name: "Export" });
    await within(card).findByText("5 tasks");
    const exportBtn = within(card).getByRole("button", { name: "Export…" });
    const pass = within(card).getByLabelText("Passphrase");
    const again = within(card).getByLabelText("Repeat the passphrase");

    // Too short, then not matching: the button stays off and says why.
    await user.type(pass, "short");
    expect(within(card).getByRole("alert").textContent).toContain("at least 8");
    expect(exportBtn.hasAttribute("disabled")).toBe(true);
    await user.clear(pass);
    await user.type(pass, "correct horse");
    await user.type(again, "correct hors");
    expect(within(card).getByRole("alert").textContent).toContain("don't match");
    expect(exportBtn.hasAttribute("disabled")).toBe(true);
    await user.type(again, "e");
    expect(within(card).queryByRole("alert")).toBeNull();
    expect(card.textContent).toContain("zip · locked");
    await user.click(exportBtn);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].options.passphrase).toBe("correct horse");
    // It is cleared after the export.
    await waitFor(() => expect((pass as HTMLInputElement).value).toBe(""));

    // Without one, nothing about a passphrase is sent.
    await user.click(exportBtn);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1].options.passphrase).toBeUndefined();
  });

  it("exports the workspace locked, as a zip", async () => {
    const user = userEvent.setup();
    const sent: Record<string, unknown>[] = [];
    dialog.save.mockResolvedValue("C:\ws.zip");
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [],
        storage_info: () => storage,
        export_workspace: (args) => {
          sent.push(args);
          return { path: "C:\ws.zip", tickets: 4, images: 1, images_path: null };
        },
      }),
    );
    renderTab();
    const card = await screen.findByRole("region", { name: "Move to another computer" });
    await user.click(within(card).getByText("Lock the export with a passphrase"));
    await user.type(within(card).getByLabelText("Passphrase"), "correct horse");
    await user.type(within(card).getByLabelText("Repeat the passphrase"), "correct horse");
    await user.click(within(card).getByRole("button", { name: "Export" }));
    await waitFor(() => expect(sent).toEqual([{ path: "C:\ws.zip", passphrase: "correct horse" }]));
    expect(dialog.save.mock.calls[dialog.save.mock.calls.length - 1]?.[0]).toMatchObject({ filters: [{ extensions: ["zip"] }] });
  });

  it("asks for the passphrase of a locked workspace before planning the import", async () => {
    const user = userEvent.setup();
    const planned: (string | null)[] = [];
    const applied: (string | null)[] = [];
    dialog.open.mockResolvedValue("C:\in\ws.zip");
    const plan = () => ({
      mode: "merge",
      project_id: null,
      schema_version: 6,
      exported_at: Date.now(),
      counts: [{ entity: "Tasks", new: 2, updated: 0, skipped: 0, removed: 0 }],
      collisions: [],
      confirm_text: null,
      file_projects: [],
      notes_skipped: 0,
      missing_images: 0,
      in_progress_after: 0,
      wip_limit: 3,
      backup: null,
    });
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [],
        storage_info: () => storage,
        workspace_is_locked: () => true,
        plan_import: (a) => {
          planned.push((a?.passphrase as string | null) ?? null);
          if (a?.passphrase !== "correct horse") throw new Error("That passphrase doesn't open this file.");
          return plan();
        },
        apply_import: (a) => {
          applied.push((a?.passphrase as string | null) ?? null);
          return plan();
        },
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: "Import…" }));
    const dlg = await screen.findByRole("dialog");
    // Nothing is planned until a passphrase is given.
    await within(dlg).findByLabelText("Passphrase");
    expect(planned).toEqual([]);
    await user.type(within(dlg).getByLabelText("Passphrase"), "wrong one");
    await user.click(within(dlg).getByRole("button", { name: "Unlock" }));
    expect((await within(dlg).findByRole("alert")).textContent).toContain("doesn't open");
    // Try again with the right one.
    await user.clear(within(dlg).getByLabelText("Passphrase"));
    await user.type(within(dlg).getByLabelText("Passphrase"), "correct horse{Enter}");
    await within(dlg).findByRole("table", { name: "What the import changes" });
    expect(planned).toEqual(["wrong one", "correct horse"]);
    await user.click(within(dlg).getByRole("button", { name: "Apply import" }));
    await waitFor(() => expect(applied).toEqual(["correct horse"]));
  });

  it("shows key collisions and does not offer to apply", async () => {
    const user = userEvent.setup();
    dialog.open.mockResolvedValue("C:\in\ws.json");
    invoke.mockImplementation(
      fakeBackend({
        list_backups: () => [],
        storage_info: () => storage,
        plan_import: () => ({
          mode: "merge",
          project_id: null,
          schema_version: 6,
          exported_at: Date.now(),
          counts: [],
          collisions: ["PG-4: a different ticket already has this key here"],
          confirm_text: null,
          file_projects: [],
          notes_skipped: 0,
          missing_images: 0,
          in_progress_after: 0,
          wip_limit: 3,
          backup: null,
        }),
      }),
    );
    renderTab();
    await user.click(await screen.findByRole("button", { name: "Import…" }));
    const dlg = await screen.findByRole("dialog");
    expect((await within(dlg).findByRole("alert")).textContent).toContain("PG-4");
    expect(within(dlg).getByRole("button", { name: "Apply import" }).hasAttribute("disabled")).toBe(true);
  });
});
