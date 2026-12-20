// Header for per-project screens (GProjectHead): name, key, status, the
// one-line description and actions. The sidebar holds the project's
// sections (Overview, Board, Backlog, Epics, Releases), so there are no tabs
// here. A paused project shows a Resume banner.
import { useEffect, useState } from "react";
import { BoardColumnsDialog } from "./BoardColumnsDialog";
import { api } from "../api";
import { pageKeyBusy } from "../lib/keys";
import { matches } from "../lib/shortcuts";
import type { ProjectWithStats } from "../bindings/ProjectWithStats";
import { HEALTH_LABEL, healthChip } from "../lib/format";
import { useNav, type ProjectView } from "../store/nav";
import { useDataMutation } from "../store/queries";
import { useUi } from "../store/ui";
import { confirmDialog } from "./Dialog";
import { MoreMenu, type MoreItem } from "./MoreMenu";

export function ProjectHeader({ p, view }: { p: ProjectWithStats; view: ProjectView }) {
  // Shift+L opens this project's labels.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (pageKeyBusy(e)) return;
      if (matches(e, "project.labels")) {
        e.preventDefault();
        useUi.getState().openLabels(p.project.id);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [p.project.id]);
  const go = useNav((s) => s.go);
  const openProjectDialog = useUi((s) => s.openProjectDialog);
  const setStatus = useDataMutation((s: "active" | "paused" | "archived") => api.setProjectStatus(p.project.id, s));
  const del = useDataMutation(() => api.deleteProject(p.project.id));
  const { project } = p;
  const [columnsOpen, setColumnsOpen] = useState(false);

  async function remove() {
    const ok = await confirmDialog({
      title: `Delete ${project.name}?`,
      body: `${project.name} and its tasks disappear from every view. They stay in backups, and the key ${project.key} stays reserved.`,
      confirmLabel: "Delete project",
      danger: true,
    });
    if (!ok) return;
    // A failure is shown by the mutation's error toast; stay on the project.
    const deleted = await del.mutateAsync(undefined).then(
      () => true,
      () => false,
    );
    if (deleted) go({ name: "today" });
  }

  // Rarer actions live behind ⋯, with Delete last and set apart.
  const moreItems: MoreItem[] = [
    { label: "Labels", run: () => useUi.getState().openLabels(project.id) },
    ...(project.status !== "archived" ? [{ label: "Board columns…", run: () => setColumnsOpen(true) }] : []),
    ...(project.status === "active" ? [{ label: "Pause project", run: () => setStatus.mutate("paused") }] : []),
    ...(project.status === "paused" ? [{ label: "Resume project", run: () => setStatus.mutate("active") }] : []),
    project.status !== "archived"
      ? { label: "Archive project", run: () => setStatus.mutate("archived") }
      : { label: "Restore project", run: () => setStatus.mutate("paused") },
    { label: "Delete project…", run: () => void remove(), danger: true },
  ];

  return (
    <div className="project-head" data-view={view}>
      {project.status === "paused" && (
        <div className="callout callout-warn project-banner" role="status">
          <span>
            <strong>{project.name} is paused.</strong> Its tasks stay off Today and the all-projects board.
          </span>
          <button type="button" className="btn btn-sm" onClick={() => setStatus.mutate("active")}>
            Resume {project.name}
          </button>
        </div>
      )}
    <div className="page-head">
      <div className="project-title">
        <span className="sq project-sq" style={{ background: project.color }} aria-hidden="true">
          {project.name.charAt(0).toUpperCase()}
        </span>
        <div style={{ minWidth: 0 }}>
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <h1 className="page-title">{project.name}</h1>
            <span className="chip mono">{project.key}</span>
            {project.status === "active" ? (
              <span className={healthChip(p.health)} title={p.health_reason}>
                {HEALTH_LABEL[p.health]}
              </span>
            ) : (
              <span className="chip">{project.status === "paused" ? "Paused" : "Archived"}</span>
            )}
          </div>
          {project.description && <p className="page-sub muted">{project.description}</p>}
        </div>
      </div>
      <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
        <button type="button" className="btn btn-sm" onClick={() => openProjectDialog(project.id)}>
          Edit
        </button>
        <MoreMenu label={`More actions for ${project.name}`} items={moreItems} />
      </div>
    </div>
      {columnsOpen && (
        <BoardColumnsDialog projectId={project.id} projectName={project.name} onClose={() => setColumnsOpen(false)} />
      )}
    </div>
  );
}
