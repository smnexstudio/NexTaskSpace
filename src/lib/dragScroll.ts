// Native drag and drop does not scroll an inner panel, so a drop target
// outside the visible part of a page or board can't be reached. While a drag
// is on, holding it near an edge of a scrolling panel scrolls that panel,
// faster the closer it gets: up and down a page or column, and sideways
// across board columns.

const EDGE = 90;
const MAX_STEP = 20;

type Axis = "x" | "y";

function scrolls(n: Element, axis: Axis): boolean {
  const s = getComputedStyle(n);
  const o = axis === "y" ? s.overflowY : s.overflowX;
  if (o !== "auto" && o !== "scroll") return false;
  return axis === "y" ? n.scrollHeight > n.clientHeight : n.scrollWidth > n.clientWidth;
}

const page = () => (document.scrollingElement as HTMLElement | null) ?? document.documentElement;

/** Panels that scroll on `axis`, nearest first. */
function scrollersOf(el: Element | null, axis: Axis): HTMLElement[] {
  const out: HTMLElement[] = [];
  for (let n = el; n && n !== document.documentElement; n = n.parentElement) {
    if (n instanceof HTMLElement && scrolls(n, axis)) out.push(n);
  }
  const p = page();
  if (axis === "y" && p.scrollHeight > p.clientHeight) out.push(p);
  return out;
}

/** How far to scroll this frame for a pointer at `pos`, given a panel's start and end edges. */
export function edgeStep(pos: number, start: number, end: number): number {
  if (pos < start + EDGE) return -Math.ceil(MAX_STEP * Math.min(1, (start + EDGE - pos) / EDGE));
  if (pos > end - EDGE) return Math.ceil(MAX_STEP * Math.min(1, (pos - (end - EDGE)) / EDGE));
  return 0;
}

/** Scrolls the nearest panel that can still move that way. */
function nudge(panels: HTMLElement[], axis: Axis, pos: number, snapped: Map<HTMLElement, string>) {
  for (const n of panels) {
    const whole = n === page();
    const r = whole ? { top: 0, left: 0, bottom: window.innerHeight, right: window.innerWidth } : n.getBoundingClientRect();
    const [start, end] =
      axis === "y"
        ? [Math.max(r.top, 0), Math.min(r.bottom, window.innerHeight)]
        : [Math.max(r.left, 0), Math.min(r.right, window.innerWidth)];
    const step = edgeStep(pos, start, end);
    if (!step) continue;
    const at = axis === "y" ? n.scrollTop : n.scrollLeft;
    const max = axis === "y" ? n.scrollHeight - n.clientHeight : n.scrollWidth - n.clientWidth;
    if ((step < 0 && at <= 0) || (step > 0 && at >= max - 1)) continue;
    // Scroll snapping would pull small steps back.
    if (!snapped.has(n) && getComputedStyle(n).scrollSnapType !== "none") {
      snapped.set(n, n.style.scrollSnapType);
      n.style.scrollSnapType = "none";
    }
    if (axis === "y") n.scrollTop += step;
    else n.scrollLeft += step;
    return;
  }
}

/** Call from onDragStart. Stops by itself when the drag ends. */
export function startDragScroll(from: HTMLElement) {
  let x: number | null = null;
  let y = 0;
  let seen = performance.now();
  let frame = 0;
  const snapped = new Map<HTMLElement, string>();

  const over = (e: DragEvent) => {
    x = e.clientX;
    y = e.clientY;
    seen = performance.now();
  };
  const tick = () => {
    // Dragged outside the window: dragover stops, so stop scrolling too.
    if (x !== null && performance.now() - seen < 300) {
      const under = document.elementFromPoint?.(x, y) ?? null;
      for (const axis of ["y", "x"] as const) {
        // The panel under the pointer first, then the ones holding the dragged item,
        // so holding it over a header or sidebar next to a panel still scrolls it.
        const panels = [...new Set([...scrollersOf(under, axis), ...scrollersOf(from, axis)])];
        nudge(panels, axis, axis === "y" ? y : x, snapped);
      }
    }
    frame = requestAnimationFrame(tick);
  };
  const stop = () => {
    cancelAnimationFrame(frame);
    document.removeEventListener("mousemove", moved, true);
    document.removeEventListener("dragover", over, true);
    document.removeEventListener("dragend", stop, true);
    document.removeEventListener("drop", stop, true);
    for (const [n, v] of snapped) n.style.scrollSnapType = v;
  };
  // No mouse moves happen during a drag, so a move with no drag going on means it ended unseen.
  const moved = () => {
    if (performance.now() - seen > 300) stop();
  };

  document.addEventListener("dragover", over, true);
  document.addEventListener("dragend", stop, true);
  document.addEventListener("drop", stop, true);
  document.addEventListener("mousemove", moved, true);
  frame = requestAnimationFrame(tick);
}
