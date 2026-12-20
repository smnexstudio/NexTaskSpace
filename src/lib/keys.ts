// Single-key page shortcuts must not fire while the person types.

/** True when the key press goes into a text field or editor. */
export function isTyping(e: KeyboardEvent): boolean {
  const el = e.target instanceof Element ? e.target : null;
  if (!el) return false;
  if ((el as HTMLElement).isContentEditable) return true;
  return !!el.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]');
}

/** True when a page shortcut should wait: you are typing or a dialog is open.
 * Which keys it is, modifiers included, is up to `matches` in lib/shortcuts. */
export function pageKeyBusy(e: KeyboardEvent): boolean {
  return isTyping(e) || !!document.querySelector("[role=dialog]");
}
