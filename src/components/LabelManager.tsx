// A project's labels: rename, recolour from the eight label colours, delete
// (which takes the label off its tickets, recorded in their History), and add.
import { useState } from "react";
import { api } from "../api";
import type { LabelWithCount } from "../bindings/LabelWithCount";
import { invalidateData, useProjectLabels, useProjects } from "../store/queries";
import { toastError } from "../store/toast";
import { useUi } from "../store/ui";
import { ColorSwatches } from "./ColorSwatches";
import { confirmDialog, Modal } from "./Dialog";
import { Icon } from "./Icon";
import { LABEL_COLORS, LabelChip } from "./LabelChip";

export function LabelManagerHost() {
  const projectId = useUi((s) => s.labelsFor);
  const close = useUi((s) => s.closeLabels);
  if (!projectId) return null;
  return <LabelManager projectId={projectId} onClose={close} />;
}

async function run(p: Promise<unknown>) {
  try {
    await p;
    invalidateData();
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

function LabelRow({ item }: { item: LabelWithCount }) {
  const l = item.label;
  const [name, setName] = useState(l.name);

  async function rename() {
    const n = name.trim();
    if (!n || n === l.name) return setName(l.name);
    if (!(await run(api.updateLabel(l.id, n)))) setName(l.name);
  }

  async function remove() {
    const ok = await confirmDialog({
      title: `Delete the label ${l.name}?`,
      body:
        item.tickets > 0
          ? `It comes off ${item.tickets} ${item.tickets === 1 ? "task" : "tasks"}. Each task's History records the change and can put it back while the label exists.`
          : "No task uses it.",
      confirmLabel: "Delete label",
      danger: true,
    });
    if (ok) await run(api.deleteLabel(l.id));
  }

  return (
    <li className="label-row">
      <input
        className="input input-sm"
        aria-label={`Name of ${l.name}`}
        value={name}
        maxLength={30}
        onChange={(e) => setName(e.target.value)}
        onBlur={() => void rename()}
        onKeyDown={(e) => {
          if (e.key === "Enter") (e.target as HTMLInputElement).blur();
          if (e.key === "Escape") {
            e.stopPropagation();
            setName(l.name);
          }
        }}
      />
      <ColorSwatches
        name={`label-${l.id}`}
        colors={LABEL_COLORS}
        value={l.color}
        custom={false}
        label={`Colour of ${l.name}`}
        onChange={(c) => void run(api.updateLabel(l.id, undefined, c))}
      />
      <span className="faint" style={{ fontSize: 12, whiteSpace: "nowrap" }}>
        {item.tickets} {item.tickets === 1 ? "task" : "tasks"}
      </span>
      <button type="button" className="btn btn-sm btn-ghost" aria-label={`Delete ${l.name}`} title="Delete label" onClick={() => void remove()}>
        <Icon name="trash" />
      </button>
    </li>
  );
}

export function LabelManager({ projectId, onClose }: { projectId: string; onClose: () => void }) {
  const project = useProjects().data?.find((p) => p.project.id === projectId)?.project;
  const items = useProjectLabels(projectId).data ?? [];
  const used = new Set(items.map((i) => i.label.color.toUpperCase()));
  const [name, setName] = useState("");
  const [color, setColor] = useState<string>(LABEL_COLORS.find((c) => !used.has(c)) ?? LABEL_COLORS[0]);

  async function add(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    if (await run(api.createLabel(projectId, name.trim(), color))) {
      setName("");
      const next = LABEL_COLORS.find((c) => c !== color && !used.has(c));
      if (next) setColor(next);
    }
  }

  return (
    <Modal title="Labels" onClose={onClose} width={640}>
      <div className="modal-body">
        <div className="modal-title">{project ? `${project.name} labels` : "Labels"}</div>
        <p className="faint" style={{ margin: 0, fontSize: 12 }}>
          Labels belong to this project. Names are unique here, ignoring case.
        </p>
        {items.length === 0 ? (
          <p className="note">No labels yet.</p>
        ) : (
          <ul style={{ listStyle: "none", margin: 0, padding: 0 }} aria-label="Labels">
            {items.map((i) => (
              <LabelRow key={i.label.id} item={i} />
            ))}
          </ul>
        )}
        <form onSubmit={add} className="stack-12" aria-label="New label">
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <input
              className="input input-sm"
              placeholder="New label"
              aria-label="New label name"
              value={name}
              maxLength={30}
              data-autofocus
              onChange={(e) => setName(e.target.value)}
              style={{ flex: "1 1 160px" }}
            />
            <ColorSwatches name="new-label" colors={LABEL_COLORS} value={color} custom={false} label="New label colour" onChange={setColor} />
            <button type="submit" className="btn btn-sm btn-primary" disabled={!name.trim()}>
              Add label
            </button>
          </div>
          {name.trim() && (
            <span className="faint" style={{ fontSize: 12 }}>
              Preview <LabelChip l={{ name: name.trim(), color }} />
            </span>
          )}
        </form>
      </div>
      <div className="modal-foot">
        <button type="button" className="btn btn-sm" onClick={onClose} title="Close (Esc)">
          Done
        </button>
      </div>
    </Modal>
  );
}
