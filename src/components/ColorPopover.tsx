// The colour window behind the "+" swatch: a saturation/brightness square, a
// hue slider, hex and RGB fields, an optional preview, and a contrast check.
// Edits are a draft until "Use colour"; Cancel, Escape or a click outside
// leaves the colour as it was.
import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { contrastWithWhite, hexToHsv, hexToRgb, hsvToHex, normalizeHex, rgbToHex, rgbToHsv, type Hsv } from "../lib/color";

const WIDTH = 300;
const GAP = 8;

export function ColorPopover({
  anchor,
  value,
  onUse,
  onClose,
  preview,
  contrast,
}: {
  anchor: HTMLElement;
  value: string;
  onUse: (color: string) => void;
  onClose: () => void;
  /** Shows the draft colour in place, such as a project square. */
  preview?: (color: string) => ReactNode;
  /** Say whether white text stays readable on the draft colour. */
  contrast?: boolean;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [hsv, setHsv] = useState<Hsv>(() => hexToHsv(value));
  const [hexText, setHexText] = useState(() => normalizeHex(value) ?? "#4B4FD8");
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const id = useId();
  const color = hsvToHex(hsv);
  const rgb = hexToRgb(color);

  // Move the draft; keeps the hex box in step unless the person is typing in it.
  const set = (next: Hsv) => {
    setHsv(next);
    setHexText(hsvToHex(next));
  };

  useLayoutEffect(() => {
    const a = anchor.getBoundingClientRect();
    const h = ref.current?.offsetHeight ?? 380;
    const w = ref.current?.offsetWidth ?? WIDTH;
    const left = Math.max(8, Math.min(a.left, window.innerWidth - w - 8));
    let top = a.bottom + GAP;
    if (top + h > window.innerHeight - 8) top = Math.max(8, a.top - GAP - h);
    setPos({ left, top });
  }, [anchor]);

  useEffect(() => {
    ref.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
    const down = (e: MouseEvent) => {
      const t = e.target as Node;
      if (!ref.current?.contains(t) && !anchor.contains(t)) onClose();
    };
    document.addEventListener("mousedown", down);
    return () => document.removeEventListener("mousedown", down);
  }, [anchor, onClose]);

  function close() {
    onClose();
    anchor.focus();
  }

  function onKeyDown(e: KeyboardEvent) {
    e.stopPropagation(); // never let the dialog underneath see these keys
    if (e.key === "Escape") {
      e.preventDefault();
      close();
      return;
    }
    if (e.key !== "Tab" || !ref.current) return;
    const items = Array.from(ref.current.querySelectorAll<HTMLElement>("button, input, [tabindex='0']"));
    const first = items[0], last = items[items.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }

  // ---- the square ----
  const dragSV = (e: PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    set({ ...hsv, s: Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)), v: 1 - Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)) });
  };
  function svKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 0.1 : 0.01;
    const d: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] };
    const m = d[e.key];
    if (!m) return;
    e.preventDefault();
    set({ ...hsv, s: Math.min(1, Math.max(0, hsv.s + m[0])), v: Math.min(1, Math.max(0, hsv.v + m[1])) });
  }

  function typeHex(text: string) {
    setHexText(text);
    const n = normalizeHex(text);
    if (n) setHsv(hexToHsv(n));
  }
  function typeChannel(ch: "r" | "g" | "b", text: string) {
    const n = Math.min(255, Math.max(0, Math.round(Number(text) || 0)));
    const next = rgbToHsv({ ...rgb, [ch]: n });
    set(next.s === 0 || next.v === 0 ? { ...next, h: hsv.h } : next);
  }

  const ratio = contrastWithWhite(color);
  const ok = ratio >= 4.5;

  return createPortal(
    <div
      ref={ref}
      className="color-pop"
      role="dialog"
      aria-label="Pick a colour"
      style={{ left: pos?.left ?? 0, top: pos?.top ?? 0, visibility: pos ? "visible" : "hidden" }}
      onKeyDown={onKeyDown}
      onMouseDown={(e) => e.stopPropagation()}
    >
      <div
        className="color-sv"
        role="slider"
        tabIndex={0}
        data-autofocus
        aria-label="Saturation and brightness"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(hsv.s * 100)}
        aria-valuetext={`Saturation ${Math.round(hsv.s * 100)}%, brightness ${Math.round(hsv.v * 100)}%`}
        style={{ backgroundColor: `hsl(${hsv.h} 100% 50%)` }}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          dragSV(e);
        }}
        onPointerMove={(e) => e.buttons === 1 && dragSV(e)}
        onKeyDown={svKey}
      >
        <span className="color-sv-dot" style={{ left: `${hsv.s * 100}%`, top: `${(1 - hsv.v) * 100}%`, background: color }} />
      </div>
      <input
        className="color-hue"
        type="range"
        min={0}
        max={360}
        value={Math.round(hsv.h)}
        aria-label="Hue"
        onChange={(e) => set({ ...hsv, h: Number(e.target.value) })}
      />
      <div className="color-fields">
        <span className="color-now" style={{ background: color }} aria-hidden="true" />
        <label className="color-f color-f-hex">
          Hex
          <input
            className="input"
            value={hexText}
            maxLength={7}
            spellCheck={false}
            aria-invalid={normalizeHex(hexText) === null}
            onChange={(e) => typeHex(e.target.value)}
            onBlur={() => setHexText(color)}
          />
        </label>
        {(["r", "g", "b"] as const).map((ch) => (
          <label key={ch} className="color-f">
            {ch.toUpperCase()}
            <input className="input" inputMode="numeric" value={rgb[ch]} onChange={(e) => typeChannel(ch, e.target.value)} />
          </label>
        ))}
      </div>
      {preview && <div className="color-preview">{preview(color)}</div>}
      {contrast && (
        <p id={`${id}-c`} className={ok ? "color-contrast ok" : "color-contrast bad"}>
          {ok ? "White text is readable on this colour" : "White text is too faint on this colour"} · {ratio.toFixed(1)}:1
        </p>
      )}
      <div className="color-foot">
        <button type="button" className="btn btn-sm" onClick={close}>
          Cancel
        </button>
        <button
          type="button"
          className="btn btn-sm btn-primary"
          onClick={() => {
            onUse(rgbToHex(hexToRgb(color)));
            close();
          }}
        >
          Use colour
        </button>
      </div>
    </div>,
    document.body,
  );
}
