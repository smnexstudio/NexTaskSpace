// Window widths the layout steps at. Medium (720 to 1100 px): the sidebar is
// an icon rail. Narrow (under 720 px): the sidebar is a drawer, the board
// shows one column, and pages use one column. Keep in step with layout.css.
import { useEffect, useState } from "react";

export const NARROW_QUERY = "(max-width: 719px)";
export const MEDIUM_QUERY = "(max-width: 1100px)";

function matchesNow(query: string): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia(query).matches;
}

/** Whether a media query matches, kept up to date as the window resizes. */
export function useMedia(query: string): boolean {
  const [on, setOn] = useState(() => matchesNow(query));
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const m = window.matchMedia(query);
    const update = () => setOn(m.matches);
    update();
    m.addEventListener("change", update);
    return () => m.removeEventListener("change", update);
  }, [query]);
  return on;
}

/** Under 720 px. */
export function useNarrow(): boolean {
  return useMedia(NARROW_QUERY);
}

export function isNarrow(): boolean {
  return matchesNow(NARROW_QUERY);
}
