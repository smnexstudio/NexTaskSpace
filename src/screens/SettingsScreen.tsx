// Settings dialog, opened from the account menu (after Claude's Settings):
// General, Backup and data, Sync, Agents, Command line and Keyboard
// shortcuts, tabs on the left.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { api } from "../api";
import { Icon, type IconName } from "../components/Icon";
import { Modal } from "../components/Dialog";
import type { SettingsTab } from "../store/nav";
import { useUi } from "../store/ui";
import { BackupTab } from "./BackupTab";
import { AgentsTab } from "./AgentsTab";
import { SyncTab } from "./SyncTab";
import { CliTab } from "./CliTab";
import { KeysTab } from "./KeysTab";
import { ariaKeys, keysOf, matches, useKeys } from "../lib/shortcuts";
import { useNarrow } from "../lib/layout";
import { useQueryClient } from "@tanstack/react-query";
import { keys, useAppInfo, useProfilePicture, useSettings, useUpdateSettings } from "../store/queries";
import { UserAvatar, resizePicture } from "../components/UserAvatar";
import { toastError, useToasts } from "../store/toast";
import type { Theme } from "../bindings/Theme";

/** `keys`: the shortcut id that opens the tab. */
export const SETTINGS_TABS: { id: SettingsTab; label: string; icon: IconName; keys?: string }[] = [
  { id: "general", label: "General", icon: "settings", keys: "settings" },
  { id: "backup", label: "Backup and data", icon: "backup", keys: "backup" },
  { id: "sync", label: "Sync", icon: "sync" },
  { id: "agents", label: "Agents", icon: "connections", keys: "agents" },
  { id: "cli", label: "Command line", icon: "terminal" },
  { id: "keys", label: "Keyboard shortcuts", icon: "keyboard" },
];

const INTRO: Record<SettingsTab, string> = {
  backup: "Everything lives on this computer. Backups are files you own, locked with a key kept here.",
  agents:
    "Let AI agents such as Claude Code, Codex, Gemini CLI, Cursor, GitHub Copilot or Qwen Code read and update your tasks with ntscli-task. Agents work on this computer only, and every change is logged.",
  sync: "Keep your computers in step over the same Wi-Fi. No account, no cloud: changes go straight between your devices.",
  cli: "ntscli-task: add, list and move tasks from a terminal or a script.",
  keys: "Your shortcuts. Click Edit to change them.",
  general: "Your name, limits and where your data is kept.",
};

/** Mounted once in App; shows while a Settings tab is open. */
export function SettingsDialog() {
  const tab = useUi((s) => s.settingsTab);
  const close = useUi((s) => s.closeSettings);
  if (!tab) return null;
  return <SettingsBox tab={tab} onClose={close} />;
}

function SettingsBox({ tab, onClose }: { tab: SettingsTab; onClose: () => void }) {
  const open = useUi((s) => s.openSettings);
  const listRef = useRef<HTMLDivElement>(null);
  const paneRef = useRef<HTMLDivElement>(null);
  const label = SETTINGS_TABS.find((t) => t.id === tab)?.label ?? "Settings";
  // Narrow windows: the tab list becomes a dropdown at the top.
  const narrow = useNarrow();

  // A new tab starts at its top.
  useEffect(() => {
    paneRef.current?.scrollTo?.({ top: 0 });
  }, [tab]);

  function step(by: number) {
    const i = SETTINGS_TABS.findIndex((t) => t.id === tab);
    const next = SETTINGS_TABS[(i + by + SETTINGS_TABS.length) % SETTINGS_TABS.length];
    open(next.id);
    requestAnimationFrame(() => listRef.current?.querySelector<HTMLElement>(`[data-tab="${next.id}"]`)?.focus());
  }

  function onKeyDown(e: KeyboardEvent) {
    if (useKeys.getState().recording) return;
    const next = matches(e.nativeEvent, "settings.next");
    if (next || matches(e.nativeEvent, "settings.prev")) {
      e.preventDefault();
      step(next ? 1 : -1);
    }
  }

  function onListKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      step(e.key === "ArrowDown" ? 1 : -1);
    }
  }

  return (
    <Modal title="Settings" onClose={onClose} width={1120} className="settings-modal">
      <div className="settings-shell" onKeyDown={onKeyDown}>
        <div className="settings-head">
          <h2 className="modal-title">Settings</h2>
          <button type="button" className="icon-btn" aria-label="Close settings" title="Close" onClick={onClose}>
            <Icon name="close" />
          </button>
        </div>
        <div className="settings-body">
          {narrow ? (
            <div className="settings-pick">
              <label htmlFor="settings-section" className="sr-only">
                Settings section
              </label>
              <select
                id="settings-section"
                className="input"
                value={tab}
                data-autofocus=""
                onChange={(e) => open(e.target.value as SettingsTab)}
              >
                {SETTINGS_TABS.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.label}
                  </option>
                ))}
              </select>
            </div>
          ) : (
          <div
            ref={listRef}
            className="settings-tabs"
            role="tablist"
            aria-label="Settings sections"
            aria-orientation="vertical"
            onKeyDown={onListKey}
          >
            {SETTINGS_TABS.map((t) => {
              const on = t.id === tab;
              return (
                <button
                  key={t.id}
                  type="button"
                  role="tab"
                  id={`settings-tab-${t.id}`}
                  data-tab={t.id}
                  data-autofocus={on ? "" : undefined}
                  aria-selected={on}
                  aria-controls="settings-pane"
                  tabIndex={on ? 0 : -1}
                  className={on ? "settings-tab on" : "settings-tab"}
                  title={t.label}
                  aria-keyshortcuts={t.keys ? ariaKeys(keysOf(t.keys)) : undefined}
                  onClick={() => open(t.id)}
                >
                  <Icon name={t.icon} />
                  <span className="nav-label">{t.label}</span>
                </button>
              );
            })}
          </div>
          )}
          <div
            ref={paneRef}
            id="settings-pane"
            className="settings-pane"
            role={narrow ? "region" : "tabpanel"}
            aria-labelledby={narrow ? undefined : `settings-tab-${tab}`}
            aria-label={narrow ? label : undefined}
          >
            <div>
              <h3 className="settings-pane-title">{label}</h3>
              <p className="page-sub muted">{INTRO[tab]}</p>
            </div>
            {tab === "backup" && <BackupTab />}
            {tab === "sync" && <SyncTab />}
            {tab === "agents" && <AgentsTab />}
            {tab === "cli" && <CliTab />}
            {tab === "keys" && <KeysTab />}
            {tab === "general" && <GeneralTab />}
          </div>
        </div>
      </div>
    </Modal>
  );
}

function GeneralTab() {
  return (
    <div className="split">
      <div className="split-main">
        <ProfileCard />
        <AppearanceCard />
        <LimitsCard />
        <DesktopCard />
        <StorageCard />
      </div>
      <aside className="split-aside">
        <AboutCard />
      </aside>
    </div>
  );
}

function ProfileCard() {
  const settings = useSettings().data;
  const update = useUpdateSettings();
  const push = useToasts((s) => s.push);
  const [name, setName] = useState("");

  useEffect(() => {
    if (settings) setName(settings.display_name);
  }, [settings]);

  if (!settings) return null;
  const dirty = name.trim() !== settings.display_name;

  return (
    <section className="card" aria-labelledby="profile-title">
      <div className="card-head">
        <h2 id="profile-title" className="card-title">
          Profile
        </h2>
      </div>
      <PictureRow name={settings.display_name} />
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          update.mutate(
            { display_name: name.trim() },
            { onSuccess: () => push("info", "Name saved") },
          );
        }}
      >
        <div className="field" style={{ flex: 1 }}>
          <label className="field-label" htmlFor="display-name">
            Display name
          </label>
          <input
            id="display-name"
            className="input"
            value={name}
            maxLength={60}
            onChange={(e) => setName(e.target.value)}
          />
        </div>
        <button
          type="submit"
          className="btn btn-sm"
          aria-label="Save name"
          disabled={!dirty || update.isPending}
          style={{ alignSelf: "flex-end" }}
        >
          Save
        </button>
      </form>
    </section>
  );
}

/** Profile picture: chosen from a file, made small and round, kept in the database. */
function PictureRow({ name }: { name: string }) {
  const picture = useProfilePicture().data;
  const qc = useQueryClient();
  const inputRef = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);

  async function save(dataUrl: string | null) {
    setBusy(true);
    try {
      const saved = await api.setProfilePicture(dataUrl);
      qc.setQueryData(keys.profilePicture, saved);
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  }

  async function chosen(file: File | undefined) {
    if (!file) return;
    try {
      await save(await resizePicture(file));
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <div className="row">
      <UserAvatar name={name} large />
      <div style={{ flex: 1 }}>
        <div>Picture</div>
        <div className="row-hint">Shows next to your name and on your comments. It stays on this computer.</div>
      </div>
      <input
        ref={inputRef}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        className="sr-only"
        tabIndex={-1}
        aria-hidden="true"
        onChange={(e) => {
          void chosen(e.target.files?.[0]);
          e.target.value = "";
        }}
      />
      <button type="button" className="btn btn-sm" disabled={busy} onClick={() => inputRef.current?.click()}>
        Choose picture…
      </button>
      {picture && (
        <button type="button" className="btn btn-sm btn-ghost" disabled={busy} onClick={() => void save(null)}>
          Remove
        </button>
      )}
    </div>
  );
}

type LimitKey = "wip_limit" | "active_project_cap" | "daily_capacity_minutes" | "today_focus_max";
const LIMITS: { key: LimitKey; label: string; hint: string; min: number; max: number; unit?: string }[] = [
  { key: "wip_limit", label: "WIP limit", hint: "Tasks in progress across all projects. Going over asks first.", min: 1, max: 20 },
  { key: "active_project_cap", label: "Active projects", hint: "New projects past the cap start paused.", min: 1, max: 20 },
  { key: "today_focus_max", label: "Focus tasks per day", hint: "How many tasks Today lets you plan.", min: 1, max: 10 },
  {
    key: "daily_capacity_minutes",
    label: "Daily capacity",
    hint: "Hours of planned work before Today warns you.",
    min: 0.5,
    max: 16,
    unit: "h",
  },
];

const THEMES: { id: Theme; label: string }[] = [
  { id: "system", label: "System" },
  { id: "light", label: "Light" },
  { id: "dark", label: "Dark" },
];

function AppearanceCard() {
  const settings = useSettings().data;
  const update = useUpdateSettings();
  if (!settings) return null;
  return (
    <section className="card" aria-labelledby="appearance-title">
      <div className="card-head">
        <h2 id="appearance-title" className="card-title">
          Appearance
        </h2>
      </div>
      <div className="row">
        <div>
          <div id="theme-label">Theme</div>
          <div className="row-hint">System follows the Windows light or dark setting.</div>
        </div>
        <div className="seg" role="group" aria-labelledby="theme-label">
          {THEMES.map((t) => (
            <button
              key={t.id}
              type="button"
              className={settings.theme === t.id ? "on" : ""}
              aria-pressed={settings.theme === t.id}
              onClick={() => update.mutate({ theme: t.id })}
            >
              {t.label}
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}

function LimitsCard() {
  const settings = useSettings().data;
  const update = useUpdateSettings();
  const [draft, setDraft] = useState<Partial<Record<LimitKey, string>>>({});
  if (!settings) return null;
  const shown = (k: LimitKey) =>
    draft[k] ?? String(k === "daily_capacity_minutes" ? settings[k] / 60 : settings[k]);

  function commit(k: LimitKey) {
    const raw = draft[k];
    setDraft((d) => ({ ...d, [k]: undefined }));
    if (raw === undefined) return;
    const n = Number(raw);
    if (!Number.isFinite(n)) return;
    const value = k === "daily_capacity_minutes" ? Math.round(n * 60) : Math.round(n);
    if (settings && value !== settings[k]) update.mutate({ [k]: value });
  }

  return (
    <section className="card" aria-labelledby="limits-title">
      <div className="card-head">
        <h2 id="limits-title" className="card-title">
          Limits
        </h2>
      </div>
      {LIMITS.map((l) => (
        <div key={l.key} className="row">
          <div>
            <label htmlFor={`limit-${l.key}`}>{l.label}</label>
            <div className="row-hint">{l.hint}</div>
          </div>
          <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
            <input
              id={`limit-${l.key}`}
              className="input mono"
              style={{ width: 80, textAlign: "right" }}
              type="number"
              min={l.min}
              max={l.max}
              step={l.unit ? 0.5 : 1}
              value={shown(l.key)}
              onChange={(e) => setDraft((d) => ({ ...d, [l.key]: e.target.value }))}
              onBlur={() => commit(l.key)}
              onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
            />
            {/* Every row keeps the unit's space, so the fields line up. */}
            <span className="muted" style={{ width: 10 }} aria-hidden={l.unit ? undefined : true}>
              {l.unit}
            </span>
          </span>
        </div>
      ))}
    </section>
  );
}

function DesktopCard() {
  const settings = useSettings().data;
  const update = useUpdateSettings();
  if (!settings) return null;

  return (
    <section className="card" aria-labelledby="desktop-title">
      <div className="card-head">
        <h2 id="desktop-title" className="card-title">
          Window
        </h2>
      </div>
      <div className="row">
        <div>
          <div>Quick capture</div>
          <div className="row-hint">
            Its shortcut works from any app. See Keyboard shortcuts.
          </div>
        </div>
        <button type="button" className="btn btn-sm btn-ghost" onClick={() => void api.openCapture().catch(toastError)}>
          Try it
        </button>
      </div>
      <div className="row">
        <div>
          <div id="tray-label">Close to tray</div>
          <div className="row-hint">
            Closing the window keeps NexTaskSpace running in the tray, so quick capture and agents keep working. Quit
            from the tray menu.
          </div>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={settings.minimize_to_tray}
          aria-labelledby="tray-label"
          className={settings.minimize_to_tray ? "toggle on" : "toggle"}
          onClick={() => update.mutate({ minimize_to_tray: !settings.minimize_to_tray })}
        />
      </div>
    </section>
  );
}

function StorageCard() {
  return (
    <section className="card" aria-labelledby="storage-title">
      <div className="card-head">
        <h2 id="storage-title" className="card-title">
          Storage
        </h2>
      </div>
      <div className="row">
        <div>
          <div>Local</div>
          <div className="row-hint">
            Your data stays in one file on this computer. Without Sync the app makes no network calls and listens on no
            port; with Sync on, it talks only to your paired devices on the same private network.
          </div>
        </div>
      </div>
    </section>
  );
}

function AboutCard() {
  const info = useAppInfo().data;
  if (!info) return null;
  return (
    <section className="card card-pad" aria-labelledby="about-title">
      <h2 id="about-title" className="card-title" style={{ marginBottom: 12 }}>
        About
      </h2>
      <dl className="kv">
        <dt>Version</dt>
        <dd className="mono">{info.version}</dd>
        <dt>Database schema</dt>
        <dd className="mono">v{info.schema_version}</dd>
        <dt className="kv-stack">Device ID</dt>
        <dd className="kv-line">
          <span className="mono kv-value" title={info.device_id}>
            {shortId(info.device_id)}
          </span>
          <CopyButton text={info.device_id} what="Device ID" />
        </dd>
        <dt className="kv-stack">Data folder</dt>
        <dd className="kv-line">
          <span className="mono kv-value kv-path" title={info.data_dir}>
            <bdi>{info.data_dir}</bdi>
          </span>
          <OpenButton which="data" what="data folder" />
        </dd>
        <dt className="kv-stack">Log folder</dt>
        <dd className="kv-line">
          <span className="mono kv-value kv-path" title={info.log_dir}>
            <bdi>{info.log_dir}</bdi>
          </span>
          <OpenButton which="logs" what="log folder" />
        </dd>
      </dl>
    </section>
  );
}

/** The first and last few characters of a long id; the full one is in the tooltip. */
function shortId(id: string): string {
  return id.length > 16 ? `${id.slice(0, 8)}…${id.slice(-6)}` : id;
}

function CopyButton({ text, what }: { text: string; what: string }) {
  return (
    <button
      type="button"
      className="btn btn-sm btn-ghost"
      aria-label={`Copy ${what}`}
      onClick={() => {
        void navigator.clipboard?.writeText(text);
        useToasts.getState().push("info", `Copied ${what}`);
      }}
    >
      Copy
    </button>
  );
}

function OpenButton({ which, what }: { which: "data" | "logs"; what: string }) {
  return (
    <button
      type="button"
      className="btn btn-sm btn-ghost"
      aria-label={`Open ${what}`}
      onClick={() => void api.openAppFolder(which).catch(toastError)}
    >
      Open
    </button>
  );
}
