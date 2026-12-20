// A label: its colour as a dot on a tinted chip.
import type { Label } from "../bindings/Label";

/** The eight label colours (the backend accepts only these). */
export const LABEL_COLORS = ["#4B4FD8", "#0F6E62", "#A8441A", "#0B5FBD", "#9A4D00", "#7A3FB0", "#BB2F0A", "#3A3A40"] as const;

export function LabelChip({ l, small }: { l: Pick<Label, "name" | "color">; small?: boolean }) {
  return (
    <span className={small ? "label-chip chip-xs" : "label-chip"} style={{ ["--label" as string]: l.color }}>
      <span className="label-dot" aria-hidden="true" />
      {l.name}
    </span>
  );
}

/** Up to `max` chips, then "+N". */
export function LabelChips({ labels, max = 3, small }: { labels: Label[]; max?: number; small?: boolean }) {
  if (labels.length === 0) return null;
  const shown = labels.slice(0, max);
  const more = labels.length - shown.length;
  return (
    <span className="label-chips" aria-label={`Labels: ${labels.map((l) => l.name).join(", ")}`}>
      {shown.map((l) => (
        <LabelChip key={l.id} l={l} small={small} />
      ))}
      {more > 0 && (
        <span className="chip chip-xs" title={labels.slice(max).map((l) => l.name).join(", ")}>
          +{more}
        </span>
      )}
    </span>
  );
}
