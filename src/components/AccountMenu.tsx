// Account menu behind your name at the foot of the sidebar, after Claude's:
// Settings, Backup and data, Agents, Command line, keyboard shortcuts. Shortcuts show in each item's tooltip, the command
// palette and the shortcuts list (not as chips, so every label fits).
import { useEffect, useRef, type KeyboardEvent, type ReactNode } from "react";
import type { SettingsTab } from "../store/nav";
import { useAppInfo, useSettings } from "../store/queries";
import { useUi } from "../store/ui";
import { Icon, type IconName } from "./Icon";
import { UserAvatar } from "./UserAvatar";
import { ariaKeys, keysOf, useKeysOf } from "../lib/shortcuts";

type Item = {
  id: string;
  label: string;
  icon: IconName;
  /** The shortcut id whose keys show in the tooltip. */
  keys?: string;
  trailing?: ReactNode;
  run: () => void;
};

export function AccountMenu() {
  const open = useUi((s) => s.accountOpen);
  const setOpen = useUi((s) => s.setAccountOpen);
  const settings = useSettings().data;
  const accountKeys = useKeysOf("account");
  const buttonRef = useRef<HTMLButtonElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  const name = settings?.display_name ?? "";
  const agentsReadOnly = settings?.agents_can_change === false;

  // Focus the first item on open; close on a click anywhere else.
  useEffect(() => {
    if (!open) return;
    menuRef.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
    function onDown(e: MouseEvent) {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) setOpen(false);
    }
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open, setOpen]);

  const settingsAt = (tab: SettingsTab) => () => useUi.getState().openSettings(tab);

  const groups: Item[][] = [
    [
      { id: "settings", label: "Settings", icon: "settings", keys: "settings", run: settingsAt("general") },
      { id: "backup", label: "Backup and data", icon: "backup", keys: "backup", run: settingsAt("backup") },
      { id: "sync", label: "Sync", icon: "sync", run: settingsAt("sync") },
      {
        id: "agents",
        label: "Agents",
        icon: "connections",
        keys: "agents",
        run: settingsAt("agents"),
      },
      { id: "cli", label: "Command line (ntscli-task)", icon: "terminal", run: settingsAt("cli") },
    ],
    [{ id: "shortcuts", label: "Keyboard shortcuts", icon: "keyboard", keys: "shortcuts", run: () => useUi.getState().openShortcuts() }],
  ];

  function close(refocus: boolean) {
    setOpen(false);
    if (refocus) buttonRef.current?.focus();
  }

  function onMenuKey(e: KeyboardEvent) {
    const items = Array.from(menuRef.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
    const i = items.indexOf(document.activeElement as HTMLElement);
    const to = (n: number) => {
      e.preventDefault();
      items[(n + items.length) % items.length]?.focus();
    };
    switch (e.key) {
      case "ArrowDown":
        return to(i + 1);
      case "ArrowUp":
        return to(i - 1);
      case "Home":
        return to(0);
      case "End":
        return to(items.length - 1);
      case "Escape":
        e.preventDefault();
        e.stopPropagation();
        return close(true);
      case "Tab":
        return close(false);
    }
  }

  return (
    <div className="account" ref={wrapRef}>
      {open && (
        <div ref={menuRef} className="account-menu" role="menu" aria-label="Account" onKeyDown={onMenuKey}>
          <div className="account-menu-head" role="presentation">
            <UserAvatar name={name} large />
            <div style={{ minWidth: 0 }}>
              <div className="account-menu-name">{name || "You"}</div>
              <div className="account-menu-sub">Local workspace on this computer</div>
            </div>
          </div>
          {groups.map((g, gi) => (
            <div key={gi} role="group" className="account-menu-group">
              {g.map((it) => (
                <button
                  key={it.id}
                  type="button"
                  role="menuitem"
                  className="account-menu-item"
                  title={it.label}
                  aria-keyshortcuts={it.keys ? ariaKeys(keysOf(it.keys)) : undefined}
                  onClick={() => {
                    setOpen(false);
                    it.run();
                  }}
                >
                  <Icon name={it.icon} />
                  <span className="nav-label">{it.label}</span>
                  {it.trailing}
                </button>
              ))}
            </div>
          ))}
          <AboutLine />
        </div>
      )}
      <button
        ref={buttonRef}
        type="button"
        className={open ? "nav-item nav-user on" : "nav-item nav-user"}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-keyshortcuts={ariaKeys(accountKeys)}
        title="Settings, backup and agents"
        onClick={() => setOpen(!open)}
      >
        <UserAvatar name={name} />
        <span className="nav-user-text">
          <span className="nav-user-name">{name}</span>
          {agentsReadOnly && (
            <span className="nav-user-sub">
              <span className="dot" style={{ background: "var(--paused)" }} aria-hidden="true" />
              Agents read only
            </span>
          )}
        </span>
        <span className="faint" style={{ display: "inline-flex" }} aria-hidden="true">
          <Icon name="upDown" small />
        </span>
      </button>
    </div>
  );
}

function AboutLine() {
  const info = useAppInfo().data;
  return (
    <div className="account-menu-foot" role="presentation">
      NexTaskSpace{info ? ` ${info.version}` : ""} · no account, nothing leaves this computer
    </div>
  );
}
