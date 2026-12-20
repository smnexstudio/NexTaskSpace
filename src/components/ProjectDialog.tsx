// Create or edit a project: name, key (create only), description and colour.
import { useState } from "react";
import { api } from "../api";
import { PROJECT_COLORS } from "../lib/format";
import { useNav } from "../store/nav";
import { invalidateData, useProjects } from "../store/queries";
import { toastError, useToasts } from "../store/toast";
import { useUi } from "../store/ui";
import { ColorSwatches } from "./ColorSwatches";
import { Modal } from "./Dialog";

function suggestKey(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (words.length >= 2) return words.slice(0, 3).map((w) => w[0]).join("").toUpperCase();
  return name.replace(/[^A-Za-z0-9]/g, "").slice(0, 2).toUpperCase();
}

export function ProjectDialog() {
  const which = useUi((s) => s.projectDialog);
  const close = useUi((s) => s.closeProjectDialog);
  const projects = useProjects().data ?? [];
  const editing = which && which !== "new" ? projects.find((p) => p.project.id === which)?.project : undefined;
  if (!which) return null;
  return <ProjectForm key={which} editing={editing} onClose={close} />;
}

function ProjectForm({
  editing,
  onClose,
}: {
  editing?: { id: string; key: string; name: string; color: string; description: string };
  onClose: () => void;
}) {
  const go = useNav((s) => s.go);
  const push = useToasts((s) => s.push);
  const [name, setName] = useState(editing?.name ?? "");
  const [key, setKey] = useState(editing?.key ?? "");
  const [keyTouched, setKeyTouched] = useState(false);
  const [description, setDescription] = useState(editing?.description ?? "");
  const [color, setColor] = useState(editing?.color ?? PROJECT_COLORS[0]);
  const [busy, setBusy] = useState(false);
  const shownKey = editing ? editing.key : keyTouched ? key : suggestKey(name);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    try {
      if (editing) {
        await api.updateProject(editing.id, { name, color, description });
      } else {
        const created = await api.createProject({ name, key: shownKey, color, description });
        if (created.paused_by_cap) {
          push("info", `${created.project.name} was created paused: the active-project cap is reached.`);
        }
        go({ name: "project", id: created.project.id, view: "overview" });
      }
      invalidateData();
      onClose();
    } catch (err) {
      toastError(err);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title={editing ? "Edit project" : "New project"} onClose={onClose} width={460}>
      <form onSubmit={submit}>
        <div className="modal-body">
          <h2 className="modal-title">{editing ? "Edit project" : "New project"}</h2>
          <div className="field">
            <label className="field-label" htmlFor="pj-name">
              Name
            </label>
            <input
              id="pj-name"
              className="input"
              value={name}
              maxLength={60}
              required
              data-autofocus
              onChange={(e) => setName(e.target.value)}
            />
          </div>
          <div className="field">
            <label className="field-label" htmlFor="pj-key">
              Key
            </label>
            <input
              id="pj-key"
              className="input mono"
              value={shownKey}
              maxLength={5}
              disabled={!!editing}
              aria-describedby="pj-key-hint"
              onChange={(e) => {
                setKeyTouched(true);
                setKey(e.target.value.toUpperCase());
              }}
            />
            <p id="pj-key-hint" className="note">
              {editing
                ? "Keys can't change, so task keys like PG-45 stay valid."
                : `2 to 5 letters or digits. Tasks will be ${shownKey || "PG"}-1, ${shownKey || "PG"}-2 and so on.`}
            </p>
          </div>
          <div className="field">
            <label className="field-label" htmlFor="pj-desc">
              Description <span className="faint">(optional)</span>
            </label>
            <input
              id="pj-desc"
              className="input"
              value={description}
              maxLength={200}
              placeholder="One line on what this project is for"
              onChange={(e) => setDescription(e.target.value)}
            />
          </div>
          <fieldset className="field" style={{ border: 0, padding: 0, margin: 0 }}>
            <legend className="field-label" style={{ marginBottom: 6 }}>
              Colour
            </legend>
            <ColorSwatches
              name="pj-color"
              colors={PROJECT_COLORS}
              value={color}
              onChange={setColor}
              contrast
              preview={(c) => (
                <>
                  <span className="proj-sq" style={{ background: c, color: "#fff", width: 26, height: 26, borderRadius: 8, display: "inline-flex", alignItems: "center", justifyContent: "center", fontWeight: 650 }}>
                    {(name.trim()[0] ?? "P").toUpperCase()}
                  </span>
                  <strong>{name.trim() || "Project name"}</strong>
                  <span style={{ marginLeft: "auto", background: c, color: "#fff", borderRadius: 99, padding: "2px 8px", fontSize: 11, fontWeight: 600 }}>{shownKey || "KEY"}</span>
                </>
              )}
            />
          </fieldset>
        </div>
        <div className="modal-foot">
          <button type="button" className="btn btn-sm" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-sm btn-primary" disabled={busy || !name.trim()}>
            {editing ? "Save" : "Create project"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
