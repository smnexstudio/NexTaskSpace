// Colour picker: preset swatches plus "+" for any colour. "+" opens the colour
// popover; a custom colour shows in the "+" swatch once picked.
import { useRef, useState, type ReactNode } from "react";
import { ColorPopover } from "./ColorPopover";
import { Icon } from "./Icon";

export function ColorSwatches({
  name,
  colors,
  value,
  onChange,
  label = "Colour",
  custom: allowCustom = true,
  preview,
  contrast,
}: {
  name: string;
  colors: readonly string[];
  value: string;
  onChange: (color: string) => void;
  label?: string;
  /** Offer "+" for any colour (off for fixed palettes such as labels). */
  custom?: boolean;
  /** In the colour popover: the draft colour shown in place. */
  preview?: (color: string) => ReactNode;
  /** In the colour popover: check white text on the draft colour. */
  contrast?: boolean;
}) {
  const upper = value.toUpperCase();
  const custom = !colors.some((c) => c.toUpperCase() === upper);
  const plus = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  return (
    <div className="swatches" role="radiogroup" aria-label={label}>
      {colors.map((c) => (
        <label key={c} className="swatch" style={{ background: c }}>
          <input type="radio" name={name} value={c} checked={c.toUpperCase() === upper} onChange={() => onChange(c)} aria-label={c} />
        </label>
      ))}
      {allowCustom && (
        <>
          <button
            ref={plus}
            type="button"
            className={custom ? "swatch swatch-custom on" : "swatch swatch-custom"}
            style={custom ? { background: value } : undefined}
            title="Pick any colour"
            aria-label="Pick any colour"
            aria-haspopup="dialog"
            aria-expanded={open}
            onClick={() => setOpen((o) => !o)}
          >
            {!custom && <Icon name="plus" small />}
          </button>
          {open && plus.current && (
            <ColorPopover
              anchor={plus.current}
              value={value}
              preview={preview}
              contrast={contrast}
              onUse={onChange}
              onClose={() => setOpen(false)}
            />
          )}
        </>
      )}
    </div>
  );
}
