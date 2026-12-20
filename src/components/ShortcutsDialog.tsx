// "?" anywhere outside a text field: every keyboard shortcut in one list,
// with your keys. Change them in Settings › Keyboard shortcuts. The two
// "from any app" ones are left out where they can't work (Linux Wayland).
import { FIXED, SHORTCUTS, keyParts, useKeys } from "../lib/shortcuts";
import { useAppInfo } from "../store/queries";
import { useUi } from "../store/ui";
import { Modal } from "./Dialog";

type Group = { title: string; rows: [keys: string, what: string][] };

function groups(keys: Record<string, string>, noGlobal: boolean): Group[] {
  const out: Group[] = [];
  for (const s of SHORTCUTS) {
    const k = keys[s.id];
    if (!k || (noGlobal && s.os)) continue;
    let g = out.find((x) => x.title === s.group);
    if (!g) out.push((g = { title: s.group, rows: [] }));
    g.rows.push([k, s.label]);
  }
  out.push({ title: "Can't be changed", rows: FIXED.map((f) => [f.keys, f.label]) });
  return out;
}

export function ShortcutsDialog() {
  const open = useUi((s) => s.shortcutsOpen);
  const close = useUi((s) => s.closeShortcuts);
  const keys = useKeys((s) => s.keys);
  const noGlobal = useAppInfo().data?.global_shortcuts === false;
  if (!open) return null;
  return (
    <Modal
      title="Keyboard shortcuts"
      onClose={close}
      width={560}
      footer={
        <>
          <button
            type="button"
            className="btn btn-sm btn-ghost"
            onClick={() => {
              close();
              useUi.getState().openSettings("keys");
            }}
          >
            Change shortcuts
          </button>
          <button type="button" className="btn btn-sm" data-autofocus onClick={close}>
            Close
          </button>
        </>
      }
    >
      <div className="modal-body">
        <h2 className="modal-title">Keyboard shortcuts</h2>
        <div className="shortcut-groups">
          {groups(keys, noGlobal).map((g) => (
            <section key={g.title}>
              <h3 className="shortcut-group-title">{g.title}</h3>
              <dl className="shortcut-list">
                {g.rows.map(([combo, what]) => (
                  <div key={what} className="shortcut-row">
                    <dt>
                      {keyParts(combo).map((k, i) => (
                        <kbd key={i} className="kbd">
                          {k}
                        </kbd>
                      ))}
                    </dt>
                    <dd>{what}</dd>
                  </div>
                ))}
              </dl>
            </section>
          ))}
        </div>
      </div>
    </Modal>
  );
}
