// Unit tests for the small helpers in src/lib that the screen tests only
// reach indirectly: keys, layout, theme, moves, unsaved and blobs.
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invoke, setTheme, api, dialogs, toastError } = vi.hoisted(() => ({
  invoke: vi.fn(),
  setTheme: vi.fn(() => Promise.resolve()),
  api: { moveTicket: vi.fn(), updateTicket: vi.fn(), setUnsaved: vi.fn(() => Promise.resolve()) },
  dialogs: { confirm: vi.fn(), prompt: vi.fn(), choice: vi.fn() },
  toastError: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...a: unknown[]) => invoke(...a),
  convertFileSrc: () => {
    throw new Error("not in Tauri");
  },
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ setTheme }) }));

vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api }));
vi.mock("../components/Dialog", () => ({
  confirmDialog: (o: unknown) => dialogs.confirm(o),
  promptDialog: (o: unknown) => dialogs.prompt(o),
  choiceDialog: (o: unknown) => dialogs.choice(o),
}));
vi.mock("../store/toast", () => ({ toastError: (e: unknown) => toastError(e) }));
vi.mock("../store/queries", () => ({ invalidateData: vi.fn() }));

import { ApiError } from "../api";
import { blobUrl, formatBytes, MAX_ATTACHMENT_BYTES, prepareFile, uploadFile } from "../lib/blobs";
import { isTyping, pageKeyBusy } from "../lib/keys";
import { isNarrow, useMedia } from "../lib/layout";
import { cancelTicket, editCancelReason, moveTicket } from "../lib/moves";
import { resolveTheme, useApplyTheme } from "../lib/theme";
import { askToLeave, hasUnsaved, setUnsaved } from "../lib/unsaved";
import { useNav } from "../store/nav";

beforeEach(() => {
  vi.clearAllMocks();
  document.body.innerHTML = "";
});

const keyOn = (el: Element) => {
  const e = new KeyboardEvent("keydown", { key: "n" });
  Object.defineProperty(e, "target", { value: el });
  return e;
};

describe("keys", () => {
  it("knows when a key press goes into a text field", () => {
    const input = document.createElement("input");
    const editor = document.createElement("div");
    editor.setAttribute("contenteditable", "true");
    const inner = document.createElement("span");
    editor.append(inner);
    const button = document.createElement("button");
    document.body.append(input, editor, button);
    expect(isTyping(keyOn(input))).toBe(true);
    expect(isTyping(keyOn(inner))).toBe(true);
    expect(isTyping(keyOn(button))).toBe(false);
  });

  it("holds page shortcuts while a dialog is open", () => {
    const button = document.createElement("button");
    document.body.append(button);
    expect(pageKeyBusy(keyOn(button))).toBe(false);
    const dialog = document.createElement("div");
    dialog.setAttribute("role", "dialog");
    document.body.append(dialog);
    expect(pageKeyBusy(keyOn(button))).toBe(true);
  });
});

describe("layout", () => {
  let listeners: Array<() => void> = [];
  let matches = false;
  beforeEach(() => {
    listeners = [];
    window.matchMedia = ((q: string) => ({
      media: q,
      get matches() {
        return matches;
      },
      addEventListener: (_: string, f: () => void) => listeners.push(f),
      removeEventListener: (_: string, f: () => void) => (listeners = listeners.filter((x) => x !== f)),
    })) as unknown as typeof window.matchMedia;
  });

  it("follows the window as it is resized, and stops listening on unmount", () => {
    matches = false;
    const { result, unmount } = renderHook(() => useMedia("(max-width: 719px)"));
    expect(result.current).toBe(false);
    matches = true;
    act(() => listeners.forEach((f) => f()));
    expect(result.current).toBe(true);
    expect(isNarrow()).toBe(true);
    unmount();
    expect(listeners).toHaveLength(0);
  });
});

describe("theme", () => {
  it("resolves system to the Windows setting", () => {
    expect(resolveTheme("system", true)).toBe("dark");
    expect(resolveTheme("system", false)).toBe("light");
    expect(resolveTheme("light", true)).toBe("light");
    expect(resolveTheme("dark", false)).toBe("dark");
  });

  it("puts the theme on the page and the window", () => {
    window.matchMedia = (() => ({ matches: true, addEventListener() {}, removeEventListener() {} })) as never;
    renderHook(() => useApplyTheme("dark"));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(setTheme).toHaveBeenCalledWith("dark");
    renderHook(() => useApplyTheme("system"));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(setTheme).toHaveBeenLastCalledWith(null);
  });
});

describe("moves", () => {
  const t = { id: "t1", key: "PG-1" };

  it("moves a ticket", async () => {
    api.moveTicket.mockResolvedValue({ id: "t1", status: "done" });
    expect(await moveTicket(t, "done")).toEqual({ id: "t1", status: "done" });
    expect(dialogs.confirm).not.toHaveBeenCalled();
  });

  it("asks before going over the WIP limit, then retries with consent", async () => {
    api.moveTicket.mockRejectedValueOnce(new ApiError("wip_limit", "3 tasks are in progress.")).mockResolvedValueOnce({ id: "t1" });
    dialogs.confirm.mockResolvedValue(true);
    expect(await moveTicket(t, "in_progress")).toEqual({ id: "t1" });
    expect(dialogs.confirm.mock.calls[0][0].body).toContain("Move PG-1 to In progress anyway?");
    expect(api.moveTicket.mock.calls[1][0]).toMatchObject({ confirm_over_wip: true });
  });

  it("leaves the ticket when the person says no, and shows other errors", async () => {
    api.moveTicket.mockRejectedValueOnce(new ApiError("wip_limit", "Full."));
    dialogs.confirm.mockResolvedValue(false);
    expect(await moveTicket(t, "in_progress")).toBeNull();
    expect(api.moveTicket).toHaveBeenCalledTimes(1);

    api.moveTicket.mockRejectedValueOnce(new ApiError("not_found", "Gone"));
    expect(await moveTicket(t, "done")).toBeNull();
    expect(toastError).toHaveBeenCalledTimes(1);
  });

  it("cancels with a trimmed reason, or not at all when backed out", async () => {
    dialogs.prompt.mockResolvedValueOnce(null);
    expect(await cancelTicket(t)).toBeNull();
    expect(api.moveTicket).not.toHaveBeenCalled();

    dialogs.prompt.mockResolvedValueOnce("  Not needed  ");
    api.moveTicket.mockResolvedValue({ id: "t1", status: "cancelled" });
    await cancelTicket(t);
    expect(api.moveTicket).toHaveBeenCalledWith({ id: "t1", status: "cancelled", reason: "Not needed" });

    dialogs.prompt.mockResolvedValueOnce("   ");
    await cancelTicket(t);
    expect(api.moveTicket).toHaveBeenLastCalledWith({ id: "t1", status: "cancelled", reason: undefined });
  });

  it("edits the cancel reason only when it changed", async () => {
    dialogs.prompt.mockResolvedValueOnce("Same");
    await editCancelReason({ ...t, cancel_reason: "Same" });
    expect(api.updateTicket).not.toHaveBeenCalled();
    dialogs.prompt.mockResolvedValueOnce("");
    await editCancelReason({ ...t, cancel_reason: "Old" });
    expect(api.updateTicket).toHaveBeenCalledWith("t1", { cancel_reason: null });
  });
});

describe("unsaved", () => {
  afterEach(async () => {
    dialogs.choice.mockResolvedValue("discard");
    await askToLeave();
  });

  it("guards leaving while edits are open, and clears the guard after", () => {
    expect(hasUnsaved()).toBe(false);
    setUnsaved("desc", { label: "description", save: async () => true });
    expect(hasUnsaved()).toBe(true);
    expect(useNav.getState().guard).toBe(askToLeave);
    expect(api.setUnsaved).toHaveBeenLastCalledWith(true);
    setUnsaved("desc", null);
    expect(useNav.getState().guard).toBeNull();
    expect(api.setUnsaved).toHaveBeenLastCalledWith(false);
  });

  it("saves everything, or stays when a save fails", async () => {
    const saveA = vi.fn(async () => true);
    setUnsaved("a", { label: "description", save: saveA });
    setUnsaved("b", { label: "comment", save: async () => false });
    dialogs.choice.mockResolvedValueOnce("save");
    expect(await askToLeave()).toBe(false);
    expect(dialogs.choice.mock.calls[0][0].body).toContain("description and comment");
    expect(saveA).toHaveBeenCalled();
    expect(hasUnsaved()).toBe(true);
  });

  it("stays on Keep editing and leaves on Discard", async () => {
    setUnsaved("a", { label: "description", save: async () => true });
    dialogs.choice.mockResolvedValueOnce("stay");
    expect(await askToLeave()).toBe(false);
    dialogs.choice.mockResolvedValueOnce("discard");
    expect(await askToLeave()).toBe(true);
    expect(hasUnsaved()).toBe(false);
  });
});

describe("blobs", () => {
  it("formats sizes and gives stored blobs a stable URL outside Tauri", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
    expect(blobUrl("abc")).toBe("nts://localhost/abc");
  });

  it("passes files that are not photos through unchanged", async () => {
    for (const f of [new File(["hello"], "notes.txt", { type: "text/plain" }), new File(["<svg/>"], "logo.svg", { type: "image/svg+xml" })]) {
      const p = await prepareFile(f, false);
      expect(p.name).toBe(f.name);
      expect(p.mime).toBe(f.type);
      expect(p.bytes.byteLength).toBe(f.size);
    }
  });

  it("refuses files over 25 MB and sends the rest with their details", async () => {
    const big = { bytes: new Uint8Array(MAX_ATTACHMENT_BYTES + 1), name: "big.bin", mime: "application/octet-stream" };
    await expect(uploadFile("t1", big)).rejects.toMatchObject({ code: "validation" });
    expect(invoke).not.toHaveBeenCalled();

    invoke.mockResolvedValue({ id: "a1" });
    await uploadFile("t 1", { bytes: new Uint8Array(3), name: "photo é.webp", mime: "image/webp", width: 10, height: 20 });
    const [cmd, , opts] = invoke.mock.calls[0];
    expect(cmd).toBe("upload_attachment");
    expect(opts.headers).toEqual({
      "x-ticket-id": "t%201",
      "x-filename": encodeURIComponent("photo é.webp"),
      "x-mime": "image%2Fwebp",
      "x-width": "10",
      "x-height": "20",
    });
  });
});
