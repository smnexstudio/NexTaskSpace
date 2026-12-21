// Every keyboard shortcut in one list (design GNoteMenuShortcutsExport,
// part 2). Key handlers ask `matches(e, id)`; the shortcuts list, tooltips,
// the palette and menus show `keysOf(id)`. Your changes live in settings:
// `shortcuts` for in-app keys (only those that differ from the default), and
// `quick_capture_shortcut` / `note_shortcut` for the two that Windows runs
// from any app.
//
// Keys are written "Ctrl+Shift+B": modifiers in the order Ctrl, Alt, Shift,
// then one key. Letters and digits come from the physical key (e.code), so
// Shift or a keyboard layout doesn't change them. For punctuation the
// character counts and Shift is dropped: "?" rather than "Shift+/".
import { create } from "zustand";

export type ShortcutGroup = "From any app" | "Anywhere in the app" | "Board and Today" | "Inbox" | "Task page" | "Settings";

export type ShortcutDef = {
  id: string;
  label: string;
  group: ShortcutGroup;
  keys: string;
  /** Registered with Windows, so it works from any app. Stored in its own setting. */
  os?: "capture" | "note";
  /** Runs even while you type in a text field, so it needs Ctrl or Alt. */
  needsModifier?: boolean;
  /** Words to find it by, besides the label. */
  find?: string;
};

export const SHORTCUTS: ShortcutDef[] = [
  { id: "capture", label: "Quick capture, from any app", group: "From any app", keys: "Ctrl+Alt+Space", os: "capture", needsModifier: true },
  { id: "note", label: "New note in the Notes panel, from any app", group: "From any app", keys: "Ctrl+Alt+N", os: "note", needsModifier: true },

  { id: "palette", label: "Search, jump to a task or run a command", group: "Anywhere in the app", keys: "Ctrl+K", needsModifier: true, find: "palette" },
  { id: "newTask", label: "New task", group: "Anywhere in the app", keys: "Ctrl+N", needsModifier: true, find: "ticket create" },
  { id: "toInbox", label: "Send a thought to the Inbox", group: "Anywhere in the app", keys: "Ctrl+Shift+N", needsModifier: true, find: "capture" },
  { id: "go.today", label: "Today", group: "Anywhere in the app", keys: "Alt+1", find: "go" },
  { id: "go.board", label: "Board, all projects", group: "Anywhere in the app", keys: "Alt+2", find: "go" },
  { id: "go.inbox", label: "Inbox", group: "Anywhere in the app", keys: "Alt+3", find: "go" },
  { id: "go.parking", label: "Parking lot", group: "Anywhere in the app", keys: "Alt+4", find: "go parked" },
  { id: "go.list", label: "All tasks", group: "Anywhere in the app", keys: "Alt+5", find: "go list" },
  { id: "go.overdue", label: "Overdue tasks, active projects", group: "Anywhere in the app", keys: "Alt+6", find: "go due" },
  { id: "go.week", label: "Due this week, active projects", group: "Anywhere in the app", keys: "Alt+7", find: "go due" },
  { id: "go.calendar", label: "Calendar", group: "Anywhere in the app", keys: "Alt+8", find: "go dates due month week" },
  { id: "go.reports", label: "Reports", group: "Anywhere in the app", keys: "Alt+9", find: "go charts stats" },
  { id: "back", label: "Back", group: "Anywhere in the app", keys: "Alt+Backspace" },
  { id: "settings", label: "Settings", group: "Anywhere in the app", keys: "Ctrl+,", needsModifier: true, find: "preferences" },
  { id: "backup", label: "Backup and data", group: "Anywhere in the app", keys: "Ctrl+Shift+B", needsModifier: true },
  { id: "agents", label: "Agents", group: "Anywhere in the app", keys: "Ctrl+Shift+M", needsModifier: true, find: "claude skill ai" },
  { id: "account", label: "Account menu", group: "Anywhere in the app", keys: "Ctrl+Shift+A", needsModifier: true },
  { id: "exportWorkspace", label: "Export the workspace", group: "Anywhere in the app", keys: "Ctrl+Shift+E", needsModifier: true, find: "move computer" },
  { id: "importWorkspace", label: "Import a workspace file", group: "Anywhere in the app", keys: "Ctrl+Shift+O", needsModifier: true, find: "move computer" },
  { id: "menu", label: "Open the menu in a narrow window, or switch the sidebar and icon rail", group: "Anywhere in the app", keys: "Ctrl+\\", needsModifier: true, find: "sidebar drawer rail" },
  { id: "shortcuts", label: "Keyboard shortcuts list", group: "Anywhere in the app", keys: "?", find: "help keys" },

  { id: "card.left", label: "Move the card one column left", group: "Board and Today", keys: "Alt+ArrowLeft" },
  { id: "card.right", label: "Move the card one column right", group: "Board and Today", keys: "Alt+ArrowRight" },
  { id: "focus.up", label: "Move up in today's focus", group: "Board and Today", keys: "Alt+ArrowUp" },
  { id: "focus.down", label: "Move down in today's focus", group: "Board and Today", keys: "Alt+ArrowDown" },

  { id: "inbox.next", label: "Next task", group: "Inbox", keys: "J" },
  { id: "inbox.prev", label: "Previous task", group: "Inbox", keys: "K" },
  { id: "inbox.ready", label: "Ready: move to To do", group: "Inbox", keys: "R" },
  { id: "inbox.backlog", label: "Move to Backlog", group: "Inbox", keys: "B" },
  { id: "inbox.park", label: "Park", group: "Inbox", keys: "P" },
  { id: "inbox.delete", label: "Delete", group: "Inbox", keys: "Delete" },

  { id: "ticket.edit", label: "Edit the description", group: "Task page", keys: "E" },
  { id: "ticket.comment", label: "Add a comment", group: "Task page", keys: "C" },
  { id: "ticket.history", label: "Show the History tab", group: "Task page", keys: "H" },
  { id: "ticket.labels", label: "Edit labels", group: "Task page", keys: "L" },
  { id: "ticket.undo", label: "Undo the newest change in History", group: "Task page", keys: "U" },
  { id: "project.labels", label: "Manage the project's labels (project pages)", group: "Task page", keys: "Shift+L" },

  { id: "settings.prev", label: "Previous Settings tab", group: "Settings", keys: "Ctrl+PageUp", needsModifier: true },
  { id: "settings.next", label: "Next Settings tab", group: "Settings", keys: "Ctrl+PageDown", needsModifier: true },
];

/** Keys that keep their meaning everywhere and can't be changed. */
export const FIXED: { keys: string; label: string; group: string }[] = [
  { keys: "Escape", label: "Close a dialog, menu or note options", group: "Fixed" },
  { keys: "Enter", label: "Open the focused task, or press the focused button", group: "Fixed" },
  { keys: "Tab", label: "Next control (Shift Tab: previous)", group: "Fixed" },
  { keys: "ArrowUp", label: "Move in lists and menus (all four arrows)", group: "Fixed" },
  { keys: "Ctrl+Enter", label: "Post the comment", group: "Editor" },
  { keys: "Ctrl+B", label: "Bold", group: "Editor" },
  { keys: "Ctrl+I", label: "Italic", group: "Editor" },
  { keys: "Ctrl+V", label: "Paste, images become attachments", group: "Editor" },
];

/** Keys a shortcut may not use, with the reason. */
const RESERVED: Record<string, string> = {
  Escape: "Esc closes dialogs",
  Enter: "Enter opens and presses",
  Tab: "Tab moves between controls",
  "Shift+Tab": "Shift Tab moves between controls",
  Space: "Space presses buttons",
  Backspace: "Backspace deletes text",
  ArrowUp: "Arrow keys move in lists",
  ArrowDown: "Arrow keys move in lists",
  ArrowLeft: "Arrow keys move in lists",
  ArrowRight: "Arrow keys move in lists",
  Home: "Home moves in lists",
  End: "End moves in lists",
  "Ctrl+Enter": "Ctrl Enter posts a comment",
  "Ctrl+A": "Ctrl A selects all text",
  "Ctrl+B": "Ctrl B is bold in the editor",
  "Ctrl+C": "Ctrl C copies",
  "Ctrl+I": "Ctrl I is italic in the editor",
  "Ctrl+V": "Ctrl V pastes",
  "Ctrl+X": "Ctrl X cuts",
  "Ctrl+Y": "Ctrl Y redoes",
  "Ctrl+Z": "Ctrl Z undoes",
  "Ctrl+Shift+Z": "Ctrl Shift Z redoes",
  "Alt+F4": "Alt F4 closes the window",
};

const NAMED: Record<string, string> = {
  " ": "Space",
  Esc: "Escape",
  Del: "Delete",
  Up: "ArrowUp",
  Down: "ArrowDown",
  Left: "ArrowLeft",
  Right: "ArrowRight",
};

type KeyLike = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">;

/** The keys of a key press, as stored; null for a modifier on its own. */
export function eventCombo(e: KeyLike): string | null {
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "OS"].includes(e.key)) return null;
  let key: string;
  let shift = e.shiftKey;
  if (/^Key[A-Z]$/.test(e.code)) key = e.code.slice(3);
  else if (/^Digit[0-9]$/.test(e.code)) key = e.code.slice(5);
  else if (e.key.length === 1 && e.key !== " ") {
    // Punctuation: the character already says whether Shift was down.
    key = /[a-z]/i.test(e.key) ? e.key.toUpperCase() : e.key;
    if (!/[A-Z0-9]/.test(key)) shift = false;
  } else key = NAMED[e.key] ?? e.key;
  const mods = [e.ctrlKey || e.metaKey ? "Ctrl" : "", e.altKey ? "Alt" : "", shift ? "Shift" : ""].filter(Boolean);
  return [...mods, key].join("+");
}

/** Puts written keys in the stored form: "shift+ctrl+t" → "Ctrl+Shift+T". */
export function normalize(text: string): string {
  const t = text.trim();
  if (!t) return "";
  // A lone "+" key, or "Ctrl++".
  const parts = t.endsWith("++") ? [...t.slice(0, -2).split("+"), "+"] : t === "+" ? ["+"] : t.split("+");
  const lower = parts.map((p) => p.trim().toLowerCase());
  const has = (...names: string[]) => lower.some((p) => names.includes(p));
  const last = parts[parts.length - 1].trim();
  let key = last.length === 1 ? last.toUpperCase() : (NAMED[last] ?? last.charAt(0).toUpperCase() + last.slice(1));
  if (/^arrow/i.test(key)) key = "Arrow" + key.charAt(5).toUpperCase() + key.slice(6).toLowerCase();
  if (/^page/i.test(key)) key = "Page" + key.charAt(4).toUpperCase() + key.slice(5).toLowerCase();
  const mods = [has("ctrl", "control", "cmd", "commandorcontrol") ? "Ctrl" : "", has("alt", "option") ? "Alt" : "", has("shift") ? "Shift" : ""];
  return [...mods.filter(Boolean), key].join("+");
}

const SHOWN: Record<string, string> = {
  ArrowLeft: "←",
  ArrowRight: "→",
  ArrowUp: "↑",
  ArrowDown: "↓",
  PageUp: "PgUp",
  PageDown: "PgDn",
  Delete: "Del",
  Escape: "Esc",
};

/** Keys to show, one per <kbd>: "Alt+ArrowLeft" → ["Alt", "←"]. */
export function keyParts(combo: string): string[] {
  if (!combo) return [];
  const parts = combo.endsWith("++") ? [...combo.slice(0, -2).split("+"), "+"] : combo.split("+");
  return parts.map((p) => SHOWN[p] ?? p);
}

/** Keys as one line of text, as tooltips write them: "Ctrl Shift B". */
export function keysText(combo: string): string {
  return keyParts(combo).join(" ");
}

/** For aria-keyshortcuts: "Control+Shift+B". */
export function ariaKeys(combo: string): string | undefined {
  if (!combo) return undefined;
  return combo
    .split("+")
    .map((p) => (p === "Ctrl" ? "Control" : p))
    .join("+");
}

export const DEFAULTS: Record<string, string> = Object.fromEntries(SHORTCUTS.map((s) => [s.id, s.keys]));

export function defOf(id: string): ShortcutDef | undefined {
  return SHORTCUTS.find((s) => s.id === id);
}

type SettingsLike = { shortcuts?: Record<string, string>; quick_capture_shortcut?: string; note_shortcut?: string };

/** Every shortcut's keys after your changes. "" means no shortcut. */
export function resolve(s?: SettingsLike | null): Record<string, string> {
  const out = { ...DEFAULTS };
  for (const [id, keys] of Object.entries(s?.shortcuts ?? {})) {
    if (id in out && !defOf(id)?.os) out[id] = normalize(keys);
  }
  if (s?.quick_capture_shortcut) out.capture = normalize(s.quick_capture_shortcut);
  if (s?.note_shortcut) out.note = normalize(s.note_shortcut);
  return out;
}

type KeysState = {
  keys: Record<string, string>;
  set: (keys: Record<string, string>) => void;
  /** True while the Keyboard shortcuts tab waits for new keys: no shortcut runs. */
  recording: boolean;
  setRecording: (on: boolean) => void;
};

/** The keys in use now. App.tsx refreshes it whenever settings change. */
export const useKeys = create<KeysState>((set) => ({
  keys: { ...DEFAULTS },
  set: (keys) => set({ keys }),
  recording: false,
  setRecording: (recording) => set({ recording }),
}));

/** The keys of one action, "" when it has none. */
export function keysOf(id: string): string {
  return useKeys.getState().keys[id] ?? DEFAULTS[id] ?? "";
}

/** The same, for rendering: re-renders when the keys change. */
export function useKeysOf(id: string): string {
  return useKeys((s) => s.keys[id] ?? DEFAULTS[id] ?? "");
}

/** "Label (Ctrl K)" for a tooltip, or just the label when there is no shortcut. */
export function withKeys(label: string, id: string): string {
  const k = keysOf(id);
  return k ? `${label} (${keysText(k)})` : label;
}

/** True when the key press is the shortcut for `id`. */
export function matches(e: KeyLike, id: string): boolean {
  const k = keysOf(id);
  return !!k && !useKeys.getState().recording && eventCombo(e) === k;
}

/** A synthetic key press for an action, for the palette to run page shortcuts. */
export function pressShortcut(id: string) {
  const combo = keysOf(id);
  if (!combo) return;
  const parts = combo.split("+");
  const key = parts[parts.length - 1];
  const code = /^[A-Z]$/.test(key) ? `Key${key}` : /^[0-9]$/.test(key) ? `Digit${key}` : key;
  window.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: key.length === 1 ? key.toLowerCase() : key,
      code,
      ctrlKey: parts.includes("Ctrl"),
      altKey: parts.includes("Alt"),
      shiftKey: parts.includes("Shift"),
      bubbles: true,
    }),
  );
}

/** Why these keys can't be used for `id`, or null when they can. */
export function refuse(id: string, combo: string): string | null {
  const def = defOf(id);
  if (!def) return "Unknown shortcut";
  if (RESERVED[combo]) return `${RESERVED[combo]}, so it can't be a shortcut`;
  const parts = combo.split("+");
  const key = parts[parts.length - 1];
  const ctrlOrAlt = parts.includes("Ctrl") || parts.includes("Alt");
  if ((def.needsModifier || def.os) && !ctrlOrAlt) {
    return def.os
      ? "Shortcuts that work from any app need Ctrl or Alt"
      : "This one works while you type, so it needs Ctrl or Alt";
  }
  if (def.os && !/^([A-Z0-9]|Space|F[0-9]{1,2}|Arrow(Up|Down|Left|Right)|Page(Up|Down)|Home|End|Insert|Delete)$/.test(key)) {
    return "Windows shortcuts need a letter, digit, F-key or Space";
  }
  return null;
}

/** The other action already using these keys, if any. */
export function clashWith(keys: Record<string, string>, id: string): string | null {
  const k = keys[id];
  if (!k) return null;
  return SHORTCUTS.find((s) => s.id !== id && keys[s.id] === k)?.id ?? null;
}
