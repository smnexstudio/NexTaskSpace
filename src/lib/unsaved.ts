// Unsaved edits on the ticket page (description, comment drafts). While any
// exist, leaving the ticket or closing the app asks "Save changes?".
import { api } from "../api";
import { choiceDialog } from "../components/Dialog";
import { useNav } from "../store/nav";

type Entry = { label: string; save: () => Promise<boolean> };
const open = new Map<string, Entry>();

function changed() {
  const any = open.size > 0;
  useNav.setState({ guard: any ? askToLeave : null });
  void api.setUnsaved(any).catch(() => {});
}

/** Registers (or clears, with null) unsaved edits under a key. */
export function setUnsaved(key: string, entry: Entry | null) {
  const had = open.has(key);
  if (entry) open.set(key, entry);
  else open.delete(key);
  if (had !== open.has(key)) changed();
}

export const hasUnsaved = () => open.size > 0;

/**
 * Asks to save, discard or stay. Resolves true when it is fine to leave:
 * after saving everything, or after discarding.
 */
export async function askToLeave(): Promise<boolean> {
  if (!open.size) return true;
  const what = [...open.values()].map((e) => e.label).join(" and ");
  const answer = await choiceDialog({
    title: "Save changes?",
    body: `You have unsaved changes to the ${what}.`,
    choices: [
      { value: "stay", label: "Keep editing" },
      { value: "discard", label: "Discard", kind: "danger" },
      { value: "save", label: "Save", kind: "primary" },
    ],
  });
  if (answer === "save") {
    for (const [key, e] of [...open]) {
      if (!(await e.save())) return false;
      open.delete(key);
    }
    changed();
    return true;
  }
  if (answer === "discard") {
    open.clear();
    changed();
    return true;
  }
  return false;
}
