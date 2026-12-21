// Live refresh: the backend reports which tickets changed (from this app,
// an agent or the ntscli-task CLI). Only those tickets and the lists that
// show them are refetched, and changes by someone else are remembered for
// a few seconds to show "Updated by Claude just now".
import { useEffect, useState } from "react";
import { create } from "zustand";
import type { DataChanged } from "../bindings/DataChanged";
import { invalidateData, queryClient } from "./queries";

/** How long "Updated by … just now" stays. */
export const RECENT_MS = 10_000;

type Recent = { actor: string; seenAt: number };

type LiveState = {
  recent: Record<string, Recent>;
  record: (d: DataChanged, now?: number) => void;
};

export const useLive = create<LiveState>((set, get) => ({
  recent: {},
  record: (d, now = Date.now()) => {
    const next: Record<string, Recent> = {};
    for (const [id, r] of Object.entries(get().recent)) if (now - r.seenAt < RECENT_MS) next[id] = r;
    for (const c of d.tickets) {
      // The person's own edits in this window need no badge.
      if (c.actor && c.actor !== "user") next[c.ticket_id] = { actor: c.actor, seenAt: now };
    }
    set({ recent: next });
  },
}));

/** Lists and summaries that can show any ticket. */
const LISTS = ["projects", "counts", "tickets", "today", "activity", "overview", "epicStats", "releases", "history", "search", "calendar", "report"];

/** Handles one `data-changed` event; no payload means "refresh everything". */
export function applyDataChanged(d: DataChanged | null | undefined) {
  if (!d || d.other) {
    invalidateData();
    if (d) useLive.getState().record(d);
    return;
  }
  if (d.tickets.length === 0) return;
  useLive.getState().record(d);
  for (const k of LISTS) void queryClient.invalidateQueries({ queryKey: [k] });
  for (const c of d.tickets) void queryClient.invalidateQueries({ queryKey: ["ticket", c.ticket_id] });
}

/** Who changed this ticket in the last few seconds, if not the person. */
export function useRecentChange(ticketId: string): Recent | null {
  const r = useLive((s) => s.recent[ticketId]);
  const [, tick] = useState(0);
  const fresh = !!r && Date.now() - r.seenAt < RECENT_MS;
  useEffect(() => {
    if (!r || !fresh) return;
    const t = setTimeout(() => tick((n) => n + 1), RECENT_MS - (Date.now() - r.seenAt) + 50);
    return () => clearTimeout(t);
  }, [r, fresh]);
  return fresh ? r : null;
}
