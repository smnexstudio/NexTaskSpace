// GTopBar from the option G design.
import { create } from "zustand";
import { routeTitle, useNav } from "../store/nav";
import { useEpics, useProjects, useReleases } from "../store/queries";
import { useUi } from "../store/ui";
import { Icon } from "./Icon";
import { ariaKeys, useKeysOf } from "../lib/shortcuts";

/** Set by detail screens so the breadcrumb can show "Panelglass / PG-44". */
export const useCrumb = create<{ projectId: string | null; label: string | null }>(() => ({
  projectId: null,
  label: null,
}));

function Crumb({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <>
      <button type="button" className="crumb-link muted" onClick={onClick}>
        {label}
      </button>
      <span className="faint" style={{ display: "inline-flex" }} aria-hidden="true">
        <Icon name="chevronRight" small />
      </span>
    </>
  );
}

export function TopBar() {
  const { route, go } = useNav();
  const { openPalette, openNewTicket } = useUi();
  const projects = useProjects().data ?? [];
  const crumb = useCrumb();
  const searchKeys = useKeysOf("palette");
  const newKeys = useKeysOf("newTask");
  const menuKeys = useKeysOf("menu");

  const projectId = route.name === "project" ? route.id : route.name === "ticket" ? crumb.projectId : null;
  const project = projects.find((p) => p.project.id === projectId)?.project;
  // An epic's page: Project › Epics › the epic.
  const epicId = route.name === "project" && route.view === "epics" ? route.epicId : undefined;
  const epic = useEpics(epicId ? (projectId ?? undefined) : undefined).data?.find((e) => e.id === epicId);
  // A release's page: Project › Releases › the release.
  const releaseId = route.name === "project" && route.view === "releases" ? route.releaseId : undefined;
  const release = useReleases(releaseId ? (projectId ?? undefined) : undefined).data?.find(
    (r) => r.release.id === releaseId,
  )?.release;
  const current =
    route.name === "ticket"
      ? (crumb.label ?? "Task")
      : epicId
        ? (epic?.title ?? "Epic")
        : releaseId
          ? (release?.name ?? "Release")
          : routeTitle(route);

  const drawerOpen = useUi((s) => s.drawerOpen);
  return (
    <header className="topbar">
      <button
        type="button"
        className="icon-btn topbar-menu"
        aria-label="Menu"
        title="Menu"
        aria-expanded={drawerOpen}
        aria-keyshortcuts={ariaKeys(menuKeys)}
        onClick={() => useUi.getState().setDrawerOpen(!drawerOpen)}
      >
        <Icon name="menu" />
      </button>
      <nav className="crumbs" aria-label="Breadcrumb">
        {/* No root crumb: the sidebar already names the app. */}
        {project && (
          <Crumb label={project.name} onClick={() => go({ name: "project", id: project.id, view: "overview" })} />
        )}
        {project && epicId && <Crumb label="Epics" onClick={() => go({ name: "project", id: project.id, view: "epics" })} />}
        {project && releaseId && (
          <Crumb label="Releases" onClick={() => go({ name: "project", id: project.id, view: "releases" })} />
        )}
        <span className="crumbs-current" aria-current="page">
          {current}
        </span>
      </nav>
      <button
        type="button"
        className="topbar-search"
        aria-label="Search tasks and ideas"
        aria-keyshortcuts={ariaKeys(searchKeys)}
        title="Search tasks and ideas"
        onClick={() => openPalette()}
      >
        <Icon name="search" />
        <span className="topbar-search-label" aria-hidden="true">
          Search tasks and ideas
        </span>
      </button>
      <button
        type="button"
        className="btn btn-primary topbar-new"
        aria-label="New task"
        aria-keyshortcuts={ariaKeys(newKeys)}
        title="New task"
        onClick={() =>
          openNewTicket(project && project.status !== "archived" ? { projectId: project.id } : undefined)
        }
      >
        <Icon name="plus" />
        <span className="topbar-new-label">New task</span>
      </button>
    </header>
  );
}
