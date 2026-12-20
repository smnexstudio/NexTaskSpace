// A "⋯" button with a short menu of rarer actions. Destructive items go last,
// set apart by a line and shown in red, away from everyday buttons.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Icon } from "./Icon";

export type MoreItem = {
  label: string;
  run: () => void;
  /** Red, and set apart from the items above by a line. */
  danger?: boolean;
};

export function MoreMenu({ label, items, small }: { label: string; items: MoreItem[]; small?: boolean }) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  // Focus the first item on open; close on a click anywhere else.
  useEffect(() => {
    if (!open) return;
    menuRef.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
    function onDown(e: MouseEvent) {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) setOpen(false);
    }
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open]);

  function close(refocus: boolean) {
    setOpen(false);
    if (refocus) buttonRef.current?.focus();
  }

  function onMenuKey(e: KeyboardEvent) {
    const els = Array.from(menuRef.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
    const i = els.indexOf(document.activeElement as HTMLElement);
    const to = (n: number) => {
      e.preventDefault();
      els[(n + els.length) % els.length]?.focus();
    };
    switch (e.key) {
      case "ArrowDown":
        return to(i + 1);
      case "ArrowUp":
        return to(i - 1);
      case "Home":
        return to(0);
      case "End":
        return to(els.length - 1);
      case "Escape":
        e.preventDefault();
        e.stopPropagation();
        return close(true);
      case "Tab":
        return close(false);
    }
  }

  const safe = items.filter((it) => !it.danger);
  const danger = items.filter((it) => it.danger);
  const item = (it: MoreItem) => (
    <button
      key={it.label}
      type="button"
      role="menuitem"
      className={it.danger ? "more-menu-item is-danger" : "more-menu-item"}
      onClick={() => {
        close(false);
        it.run();
      }}
    >
      {it.label}
    </button>
  );

  return (
    <div className="more" ref={wrapRef}>
      <button
        ref={buttonRef}
        type="button"
        className={`btn btn-icon ${small ? "btn-sm btn-ghost" : "btn-sm"}${open ? " is-open" : ""}`}
        aria-label={label}
        title={label}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <Icon name="more" small />
      </button>
      {open && (
        <div ref={menuRef} className="more-menu" role="menu" aria-label={label} onKeyDown={onMenuKey}>
          {safe.map(item)}
          {safe.length > 0 && danger.length > 0 && <div className="more-menu-sep" role="separator" />}
          {danger.map(item)}
        </div>
      )}
    </div>
  );
}
