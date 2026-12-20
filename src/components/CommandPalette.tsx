// Ctrl+K: capture a thought to the Inbox, jump to a ticket by key or title,
// create a ticket, switch project. Whatever you type, the first option sends
// it to the Inbox, so Enter always captures; Ctrl+Enter opens New task.
import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import { notifyCreated } from "../lib/created";
import { STATUS_LABEL, statusChip } from "../lib/format";
import { useNav, type Route, type SettingsTab } from "../store/nav";
import { invalidateData, useProjects } from "../store/queries";
import { toastError } from "../store/toast";
import { useUi } from "../store/ui";
import { Modal } from "./Dialog";
import { Icon, type IconName } from "./Icon";
import { keysOf, pressShortcut } from "../lib/shortcuts";

type Item = {
  id: string;
  group: string;
  label: string;
  hint?: string;
  icon?: IconName;
  color?: string;
  chip?: { text: string; cls: string };
  run: () => void;
};

const NAV: { label: string; icon: IconName; route: Route }[] = [
  { label: "Today", icon: "today", route: { name: "today" } },
  { label: "All projects board", icon: "board", route: { name: "board" } },
  { label: "All tasks", icon: "backlog", route: { name: "list" } },
  { label: "Overdue tasks", icon: "backlog", route: { name: "list", due: "overdue" } },
  { label: "Due this week", icon: "backlog", route: { name: "list", due: "week" } },
  { label: "Inbox", icon: "inbox", route: { name: "inbox" } },
  { label: "Parking lot", icon: "parking", route: { name: "parking" } },
];

/** Settings dialog tabs, also in the account menu. */
const SETTINGS: { label: string; icon: IconName; tab: SettingsTab }[] = [
  { label: "Settings", icon: "settings", tab: "general" },
  { label: "Backup and data", icon: "backup", tab: "backup" },
  { label: "Sync with my devices", icon: "sync", tab: "sync" },
  { label: "Agents", icon: "connections", tab: "agents" },
  { label: "Command line (ntscli-task)", icon: "terminal", tab: "cli" },
  { label: "Keyboard shortcuts settings", icon: "keyboard", tab: "keys" },
];


export function CommandPalette() {
  const open = useUi((s) => s.paletteOpen);
  const close = useUi((s) => s.closePalette);
  const mode = useUi((s) => s.paletteMode);
  if (!open) return null;
  return <Palette onClose={close} capture={mode === "capture"} />;
}

function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = window.setTimeout(() => setV(value), ms);
    return () => window.clearTimeout(t);
  }, [value, ms]);
  return v;
}

function Palette({ onClose, capture }: { onClose: () => void; capture: boolean }) {
  const [text, setText] = useState("");
  const [active, setActive] = useState(0);
  const go = useNav((s) => s.go);
  const { openNewTicket, openProjectDialog } = useUi();
  const projects = useProjects().data ?? [];
  const q = useDebounced(text.trim(), 120);
  const tickets = useQuery({
    queryKey: ["search", q],
    queryFn: () => api.searchTickets(q, 8),
    enabled: q.length > 0,
  }).data;

  const items = useMemo<Item[]>(() => {
    const needle = text.trim().toLowerCase();
    const match = (s: string) => !needle || s.toLowerCase().includes(needle);
    const out: Item[] = [];
    const nav = (route: Route) => () => {
      onClose();
      go(route);
    };
    if (needle) {
      const typed = text.trim();
      out.push({
        id: "capture",
        group: "Capture",
        label: `Send “${typed}” to Inbox`,
        icon: "inbox",
        run: () => {
          onClose();
          api
            .captureTicket(typed)
            .then((t) => {
              invalidateData();
              notifyCreated(t, "sent to Inbox");
            })
            .catch(toastError);
        },
      });
    }
    for (const t of needle ? (tickets ?? []) : []) {
      out.push({
        id: `t-${t.id}`,
        group: "Tasks",
        label: t.title,
        hint: t.key,
        color: t.project_color,
        chip: { text: STATUS_LABEL[t.status], cls: statusChip(t.status) },
        run: nav({ name: "ticket", id: t.id }),
      });
    }
    out.push({
      id: "new-ticket",
      group: "Actions",
      label: needle ? `New task “${text.trim()}”…` : "New task",
      icon: "plus",
      run: () => openNewTicket(needle ? { title: text.trim() } : undefined),
    });
    if (match("new project create project")) {
      out.push({ id: "new-project", group: "Actions", label: "Create project", icon: "plus", run: () => openProjectDialog("new") });
    }
    for (const p of projects) {
      if (p.project.status === "archived") continue;
      if (!match(`${p.project.name} ${p.project.key}`)) continue;
      out.push({
        id: `p-${p.project.id}`,
        group: "Projects",
        label: p.project.name,
        hint: p.project.status === "paused" ? `${p.project.key} · paused` : p.project.key,
        color: p.project.color,
        run: nav({ name: "project", id: p.project.id, view: "board" }),
      });
    }
    if (useNav.getState().route.name === "ticket") {
      // Ticket page actions run through their page shortcuts.
      const press = (id: string) => () => {
        onClose();
        setTimeout(() => pressShortcut(id), 0);
      };
      const pageActions: [string, string][] = [
        ["ticket.edit", "Edit the description"],
        ["ticket.comment", "Add a comment"],
        ["ticket.history", "Show task history"],
        ["ticket.labels", "Edit labels"],
      ];
      for (const [id, label] of pageActions) {
        if (match(`${label} task`) && keysOf(id)) out.push({ id: `page-${id}`, group: "This task", label, icon: "bolt", run: press(id) });
      }
    }
    const r = useNav.getState().route;
    if (r.name === "project" && match("manage labels project")) {
      out.push({ id: "labels", group: "Actions", label: "Manage labels", icon: "bolt", run: () => useUi.getState().openLabels(r.id) });
    }
    const transfer = (t: "export" | "import") => () => {
      onClose();
      useUi.getState().openSettings("backup");
      useUi.getState().requestTransfer(t);
    };
    if (match("export workspace move computer json backup")) {
      out.push({ id: "export-ws", group: "Actions", label: "Export workspace", icon: "backup", run: transfer("export") });
    }
    if (match("import workspace merge replace move computer json")) {
      out.push({ id: "import-ws", group: "Actions", label: "Import workspace…", icon: "backup", run: transfer("import") });
    }
    if (match("account menu settings backup agents")) {
      out.push({ id: "account", group: "Actions", label: "Account menu", icon: "settings", run: () => useUi.getState().setAccountOpen(true) });
    }
    if (match("keyboard shortcuts keys help")) {
      out.push({ id: "shortcuts", group: "Actions", label: "Keyboard shortcuts", icon: "bolt", run: () => useUi.getState().openShortcuts() });
    }
    for (const n of NAV) {
      if (match(n.label)) out.push({ id: `n-${n.label}`, group: "Go to", label: n.label, icon: n.icon, run: nav(n.route) });
    }
    for (const t of SETTINGS) {
      if (match(`${t.label} settings`)) {
        out.push({ id: `s-${t.tab}`, group: "Go to", label: t.label, icon: t.icon, run: () => useUi.getState().openSettings(t.tab) });
      }
    }
    return out;
  }, [text, tickets, projects, go, onClose, openNewTicket, openProjectDialog]);

  useEffect(() => setActive(0), [text, tickets]);
  const current = Math.min(active, Math.max(0, items.length - 1));

  function onKeyDown(e: React.KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => Math.min(a + 1, items.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => Math.max(a - 1, 0));
    } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      const typed = text.trim();
      openNewTicket(typed ? { title: typed } : undefined);
    } else if (e.key === "Enter") {
      e.preventDefault();
      items[current]?.run();
    }
  }

  let lastGroup = "";
  return (
    <Modal title="Command palette" onClose={onClose} width={600} placement="top">
      <div className="palette">
        <div className="palette-input">
          <Icon name="search" />
          <input
            className="palette-field"
            placeholder={capture ? "Type a thought to send to the Inbox" : "Search tasks, or type a thought to capture"}
            value={text}
            data-autofocus
            role="combobox"
            aria-expanded="true"
            aria-controls="palette-list"
            aria-activedescendant={items[current] ? `pal-${items[current].id}` : undefined}
            aria-label="Search"
            onChange={(e) => setText(e.target.value)}
            onKeyDown={onKeyDown}
          />
        </div>
        <ul id="palette-list" className="palette-list" role="listbox" aria-label="Results">
          {items.map((it, i) => {
            const header = it.group !== lastGroup ? it.group : null;
            lastGroup = it.group;
            return (
              <li key={it.id} role="presentation">
                {header && <div className="palette-group">{header}</div>}
                <div
                  id={`pal-${it.id}`}
                  role="option"
                  aria-selected={i === current}
                  className={i === current ? "palette-item on" : "palette-item"}
                  onMouseEnter={() => setActive(i)}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    it.run();
                  }}
                >
                  {it.color ? <span className="sqs" style={{ background: it.color }} /> : it.icon ? <Icon name={it.icon} /> : null}
                  <span className="palette-label">{it.label}</span>
                  {it.chip && <span className={it.chip.cls}>{it.chip.text}</span>}
                  {it.hint && <span className="key">{it.hint}</span>}
                </div>
              </li>
            );
          })}
        </ul>
      </div>
    </Modal>
  );
}
