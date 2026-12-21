// GSidebar from the option G design.
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { ProjectWithStats } from "../bindings/ProjectWithStats";
import type { SyncStatus } from "../bindings/SyncStatus";
import { timeAgo } from "../lib/format";
import { useNav, type Route } from "../store/nav";
import { useCounts, useEpics, useNotes, useProjects, useReleases, useSyncStatus } from "../store/queries";
import { useUi } from "../store/ui";
import { AccountMenu } from "./AccountMenu";
import { Icon, type IconName } from "./Icon";
import { ariaKeys, useKeysOf } from "../lib/shortcuts";
import { MEDIUM_QUERY, useMedia, useNarrow } from "../lib/layout";

type NavLinkProps = {
  to: Route;
  icon?: IconName;
  label: string;
  trailing?: ReactNode;
  lead?: ReactNode;
  /** The shortcut id that goes here, shown in the tooltip. */
  keys?: string;
};

function isActive(current: Route, to: Route): boolean {
  if (current.name !== to.name) return false;
  if (current.name === "project" && to.name === "project") return current.id === to.id && current.view === to.view;
  if (current.name === "ticket") return false;
  return true;
}

/** Medium windows show the sidebar as an icon rail, unless it is pinned open. */
function useRail(): boolean {
  const medium = useMedia(MEDIUM_QUERY);
  const narrow = useNarrow();
  const pinned = useUi((s) => s.sidebarPinned);
  return medium && !narrow && !pinned;
}

function agoText(ms: number): string {
  const ago = timeAgo(ms);
  return ago === "Just now" ? "just now" : ago;
}

/** One line per device, for the tooltip: "fedora: away, synced 13m ago". */
export function syncFootDetail(s: SyncStatus): string {
  return s.devices
    .map((d) => {
      const state = d.problem ? "can't be reached" : d.clock_off_ms !== null ? "clock is off" : d.online ? "here" : "away";
      const when = d.last_sync_at ? `, synced ${agoText(d.last_sync_at)}` : ", not synced yet";
      return `${d.name}: ${state}${when}`;
    })
    .join("\n");
}

/** What sync is doing, in a few words, and the dot that goes with it.
 *  Away devices (off, asleep, elsewhere) are normal, so only real problems
 *  turn it orange. */
export function syncFootLine(s: SyncStatus): { text: string; tone: "on" | "busy" | "warn" | "off" } {
  if (s.syncing) return { text: "Syncing…", tone: "busy" };
  if (s.error) return { text: "Sync needs a look", tone: "warn" };
  const total = s.devices.length;
  if (total === 0) return { text: "Sync on · no devices yet", tone: "off" };
  const stuck = s.devices.filter((d) => d.problem || d.clock_off_ms !== null);
  if (stuck.length === 1) {
    const d = stuck[0];
    return { text: d.problem ? `Can't reach ${d.name}` : `${d.name}'s clock is off`, tone: "warn" };
  }
  if (stuck.length > 1) return { text: `${stuck.length} devices need a look`, tone: "warn" };
  const here = s.devices.filter((d) => d.online).length;
  const latest = Math.max(0, ...s.devices.map((d) => d.last_sync_at ?? 0));
  if (!latest) return { text: "Sync on · not synced yet", tone: "off" };
  const synced = `Synced ${agoText(latest)}`;
  if (here === 0) return { text: total === 1 ? `${s.devices[0].name} is away · ${synced.toLowerCase()}` : `All away · ${synced.toLowerCase()}`, tone: "off" };
  if (here < total) return { text: `${synced} · ${here} of ${total} here`, tone: "on" };
  return { text: synced, tone: "on" };
}

/** Sync's state at the foot of the sidebar, only while sync is on. Opens
 *  Settings › Sync. */
function SyncFoot() {
  const s = useSyncStatus().data;
  const rail = useRail();
  if (!s?.enabled) return null;
  const { text, tone } = syncFootLine(s);
  const detail = syncFootDetail(s);
  return (
    <button
      type="button"
      className={tone === "warn" ? "sync-foot warn" : "sync-foot"}
      title={[rail ? text : null, detail].filter(Boolean).join("\n") || "Open sync settings"}
      aria-label={`${text}. Open sync settings`}
      onClick={() => useUi.getState().openSettings("sync")}
    >
      <span className={`dot sync-dot ${tone}`} aria-hidden="true" />
      {!rail && <span>{text}</span>}
    </button>
  );
}

function NavLink({ to, icon, label, trailing, lead, keys }: NavLinkProps) {
  const { route, go } = useNav();
  const on = isActive(route, to);
  const k = useKeysOf(keys ?? "");
  const rail = useRail();
  return (
    <button
      type="button"
      className={on ? "nav-item on" : "nav-item"}
      title={rail ? label : undefined}
      aria-current={on ? "page" : undefined}
      aria-keyshortcuts={keys ? ariaKeys(k) : undefined}
      onClick={() => go(to)}
    >
      {lead ?? (icon && <Icon name={icon} />)}
      <span className="nav-label">{label}</span>
      {trailing}
    </button>
  );
}

function ProjectSquare({ p, muted }: { p: ProjectWithStats; muted?: boolean }) {
  return (
    <span className="sq" style={{ background: muted ? "var(--paused)" : p.project.color }} aria-hidden="true">
      {p.project.name.charAt(0).toUpperCase()}
    </span>
  );
}

/** Counts shown at the end of a nav row, quiet unless there is something. */
function Count({ n, label }: { n: number; label: string }) {
  if (n <= 0) return null;
  return (
    <span className="faint nav-count" aria-label={`${n} ${label}`}>
      {n}
    </span>
  );
}

function ProjectLinks({ p }: { p: ProjectWithStats }) {
  const id = p.project.id;
  const epics = (useEpics(id).data ?? []).filter((e) => e.status === "active").length;
  const releases = (useReleases(id).data ?? []).filter((r) => r.release.status !== "shipped").length;
  return (
    <div className="nav-sub" id={`proj-links-${id}`}>
      <NavLink to={{ name: "project", id, view: "overview" }} icon="today" label="Overview" />
      <NavLink to={{ name: "project", id, view: "board" }} icon="board" label="Board" />
      <NavLink
        to={{ name: "project", id, view: "list" }}
        icon="backlog"
        label="Backlog"
        trailing={<Count n={p.open_count} label="open" />}
      />
      <NavLink
        to={{ name: "project", id, view: "epics" }}
        icon="bolt"
        label="Epics"
        trailing={<Count n={epics} label="active" />}
      />
      <NavLink
        to={{ name: "project", id, view: "releases" }}
        icon="release"
        label="Releases"
        trailing={<Count n={releases} label="not shipped" />}
      />
      <NavLink to={{ name: "project", id, view: "calendar" }} icon="calendar" label="Calendar" />
      <NavLink to={{ name: "project", id, view: "reports" }} icon="chart" label="Reports" />
    </div>
  );
}

/**
 * A project row: the name opens the project's Overview; the chevron only
 * shows or hides its links. One project is open at a time.
 */
function ProjectNav({ p, muted }: { p: ProjectWithStats; muted?: boolean }) {
  const { route, go } = useNav();
  const openId = useUi((s) => s.openProjectId);
  const setOpen = useUi((s) => s.setOpenProject);
  const id = p.project.id;
  const inThis = route.name === "project" && route.id === id;
  const expanded = openId === id;
  const rail = useRail();
  return (
    <div className="nav-group">
      <div className={inThis ? "nav-project-row on-project" : "nav-project-row"}>
        <button
          type="button"
          className={inThis && route.view === "overview" ? "nav-item nav-project on" : "nav-item nav-project"}
          title={rail ? p.project.name : undefined}
          aria-current={inThis && route.view === "overview" ? "page" : undefined}
          onClick={() => {
            setOpen(id);
            go({ name: "project", id, view: "overview" });
          }}
        >
          <ProjectSquare p={p} muted={muted} />
          <span className="nav-label">{p.project.name}</span>
          {!expanded && <Count n={p.open_count} label="open" />}
        </button>
        <button
          type="button"
          className="icon-btn nav-chevron"
          aria-expanded={expanded}
          aria-controls={expanded ? `proj-links-${id}` : undefined}
          aria-label={`${expanded ? "Hide" : "Show"} ${p.project.name} links`}
          onClick={() => setOpen(expanded ? null : id)}
        >
          <Icon name={expanded ? "chevronDown" : "chevronRight"} small />
        </button>
      </div>
      {expanded && <ProjectLinks p={p} />}
    </div>
  );
}

export function Sidebar() {
  const projects = useProjects().data ?? [];
  const counts = useCounts().data;
  const liveNotes = (useNotes().data ?? []).filter((n) => n.archived_at === null).length;
  const route = useNav((s) => s.route);
  const setOpenProject = useUi((s) => s.setOpenProject);
  // Opening a project (from anywhere) expands it in the sidebar.
  const routeProject = route.name === "project" ? route.id : null;
  useEffect(() => {
    if (routeProject) setOpenProject(routeProject);
  }, [routeProject, setOpenProject]);
  const openProjectDialog = useUi((s) => s.openProjectDialog);
  const [showArchived, setShowArchived] = useState(false);

  const active = projects.filter((p) => p.project.status === "active");
  const paused = projects.filter((p) => p.project.status === "paused");
  const archived = projects.filter((p) => p.project.status === "archived");

  const narrow = useNarrow();
  const medium = useMedia(MEDIUM_QUERY);
  const drawerOpen = useUi((s) => s.drawerOpen) && narrow;
  const pinned = useUi((s) => s.sidebarPinned);
  const setPinned = useUi((s) => s.setSidebarPinned);
  const navRef = useRef<HTMLElement>(null);

  // The drawer takes focus when it opens and gives it back when it closes.
  useEffect(() => {
    if (!drawerOpen) return;
    const back = document.activeElement as HTMLElement | null;
    navRef.current?.querySelector<HTMLElement>(".nav-item")?.focus();
    return () => back?.focus?.();
  }, [drawerOpen]);

  function onKeyDown(e: KeyboardEvent<HTMLElement>) {
    if (!drawerOpen) return;
    if (e.key === "Escape") {
      e.preventDefault();
      useUi.getState().setDrawerOpen(false);
      return;
    }
    // Focus stays in the drawer until it closes.
    if (e.key === "Tab") {
      const all = Array.from(navRef.current?.querySelectorAll<HTMLElement>("button, [href]") ?? []).filter(
        (el) => !el.hasAttribute("disabled"),
      );
      const first = all[0];
      const last = all[all.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last?.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first?.focus();
      }
    }
  }

  return (
    <nav
      ref={navRef}
      className="sidebar"
      aria-label="Workspace"
      role={drawerOpen ? "dialog" : undefined}
      aria-modal={drawerOpen ? true : undefined}
      onKeyDown={onKeyDown}
    >
      <div className="sidebar-brand">
        <span className="brand-mark" aria-hidden="true">
          N
        </span>
        <div className="sidebar-brand-text">
          <div className="brand-name">NexTaskSpace</div>
          <div className="muted" style={{ fontSize: 12 }}>
            {active.length} active {active.length === 1 ? "project" : "projects"}
          </div>
        </div>
        {medium && !narrow && (
          <button
            type="button"
            className="icon-btn sidebar-pin"
            aria-pressed={pinned}
            aria-label={pinned ? "Use the icon rail" : "Keep the full sidebar"}
            title={pinned ? "Use the icon rail" : "Keep the full sidebar"}
            onClick={() => setPinned(!pinned)}
          >
            <Icon name="sidebar" small />
          </button>
        )}
        {drawerOpen && (
          <button
            type="button"
            className="icon-btn"
            aria-label="Close the menu"
            title="Close the menu"
            onClick={() => useUi.getState().setDrawerOpen(false)}
          >
            <Icon name="close" small />
          </button>
        )}
      </div>

      <div className="nav-group">
        <NavLink to={{ name: "today" }} icon="today" label="Today" keys="go.today" />
        <NavLink to={{ name: "board" }} icon="board" label="All projects" keys="go.board" />
        <NavLink
          to={{ name: "inbox" }}
          icon="inbox"
          label="Inbox"
          keys="go.inbox"
          trailing={
            counts && counts.inbox > 0 ? (
              <span className="chip chip-accent nav-badge" aria-label={`${counts.inbox} in inbox`}>
                {counts.inbox}
              </span>
            ) : null
          }
        />
        <NavLink
          to={{ name: "parking" }}
          icon="parking"
          label="Parking lot"
          keys="go.parking"
          trailing={counts && counts.parked > 0 ? <span className="faint nav-count">{counts.parked}</span> : null}
        />
        <NavLink
          to={{ name: "notes" }}
          icon="note"
          label="Notes"
          trailing={liveNotes > 0 ? <span className="faint nav-count" aria-label={`${liveNotes} of 5 notes`} title={`${liveNotes} of 5 notes in use`}>{liveNotes}/5</span> : null}
        />
        <NavLink to={{ name: "calendar" }} icon="calendar" label="Calendar" keys="go.calendar" />
        <NavLink to={{ name: "reports" }} icon="chart" label="Reports" keys="go.reports" />
        <NavLink to={{ name: "history" }} icon="history" label="History" />
      </div>

      <div className="nav-group">
        <div className="nav-group-head">
          <span className="section-label">Projects</span>
          <button type="button" className="icon-btn" aria-label="Create project" onClick={() => openProjectDialog("new")}>
            <Icon name="plus" small />
          </button>
        </div>
        {projects.length === 0 && (
          <button type="button" className="nav-item" onClick={() => openProjectDialog("new")}>
            <Icon name="plus" />
            <span className="nav-label">Create your first project</span>
          </button>
        )}
        {active.map((p) => (
          <ProjectNav key={p.project.id} p={p} />
        ))}
        {paused.length > 0 && <div className="section-label nav-sublabel">Paused</div>}
        {paused.map((p) => (
          <ProjectNav key={p.project.id} p={p} muted />
        ))}
        {archived.length > 0 && (
          <button
            type="button"
            className="nav-item nav-archived"
            aria-expanded={showArchived}
            onClick={() => setShowArchived(!showArchived)}
          >
            <Icon name={showArchived ? "chevronDown" : "chevronRight"} small />
            <span className="nav-label">Archived ({archived.length})</span>
          </button>
        )}
        {showArchived &&
          archived.map((p) => (
            <NavLink
              key={p.project.id}
              to={{ name: "project", id: p.project.id, view: "list" }}
              label={p.project.name}
              lead={<ProjectSquare p={p} muted />}
            />
          ))}
      </div>

      <div className="sidebar-foot">
        <SyncFoot />
        <AccountMenu />
      </div>
    </nav>
  );
}
