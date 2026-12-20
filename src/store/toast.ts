// One toast at a time. A new message replaces the current one; messages of
// the same group (for example several "created" in a row) merge into one
// toast that counts them. Info clears itself after a few seconds, errors
// stay until dismissed, and hovering pauses the timer.
import { create } from "zustand";
import { toApiError } from "../api";

export type ToastAction = { label: string; run: () => void };

export type Toast = {
  id: number;
  kind: "info" | "error";
  text: string;
  detail?: string;
  actions?: ToastAction[];
  group?: string;
};

type PushOptions = { detail?: string; actions?: ToastAction[]; group?: string };

type ToastState = {
  toast: Toast | null;
  push: (kind: Toast["kind"], text: string, opts?: PushOptions) => void;
  /** Replaces the toast of `group` if it is showing, else shows a new one. */
  upsert: (group: string, make: (prev: Toast | null) => Omit<Toast, "id" | "group">) => void;
  dismiss: (id?: number) => void;
  pause: () => void;
  resume: () => void;
};

export const INFO_MS = 4000;

let nextId = 1;
let timer: number | undefined;
let remaining = INFO_MS;
let startedAt = 0;

function arm(get: () => ToastState, ms: number) {
  window.clearTimeout(timer);
  const t = get().toast;
  if (!t || t.kind === "error") return;
  remaining = ms;
  startedAt = Date.now();
  const id = t.id;
  timer = window.setTimeout(() => get().dismiss(id), ms);
}

export const useToasts = create<ToastState>((set, get) => ({
  toast: null,
  push: (kind, text, opts) => {
    set({ toast: { id: nextId++, kind, text, ...opts } });
    arm(get, INFO_MS);
  },
  upsert: (group, make) => {
    const cur = get().toast;
    const prev = cur && cur.group === group ? cur : null;
    set({ toast: { id: prev?.id ?? nextId++, group, ...make(prev) } });
    arm(get, INFO_MS);
  },
  dismiss: (id) => {
    const t = get().toast;
    if (t && (id === undefined || t.id === id)) {
      window.clearTimeout(timer);
      set({ toast: null });
    }
  },
  pause: () => {
    if (!get().toast) return;
    window.clearTimeout(timer);
    remaining = Math.max(1000, remaining - (Date.now() - startedAt));
  },
  resume: () => arm(get, remaining),
}));

/** Shows any thrown value as an error toast. */
export function toastError(e: unknown) {
  useToasts.getState().push("error", toApiError(e).message);
}

const LOAD_GROUP = "load-error";

/**
 * A screen's data could not be loaded. Says so, instead of letting an empty
 * screen look like an empty workspace, and offers to try again. Repeated
 * failures share one toast.
 */
export function toastLoadError(e: unknown, retry: () => void) {
  useToasts.getState().upsert(LOAD_GROUP, () => ({
    kind: "error",
    text: "Couldn't load your data",
    detail: toApiError(e).message,
    actions: [{ label: "Try again", run: retry }],
  }));
}

/** Clears the load-error toast once nothing is failing to load. */
export function clearLoadError() {
  const t = useToasts.getState().toast;
  if (t?.group === LOAD_GROUP) useToasts.getState().dismiss(t.id);
}
