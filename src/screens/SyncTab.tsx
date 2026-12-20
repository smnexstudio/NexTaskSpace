// Settings › Sync (design: Sync, boards Main and Pair): keep the person's own
// computers in step over the same network. Off by default; while off the app
// uses no network at all.
import { useEffect, useState } from "react";
import { api } from "../api";
import type { JoinMode } from "../bindings/JoinMode";
import type { NearbyDevice } from "../bindings/NearbyDevice";
import type { SyncDevice } from "../bindings/SyncDevice";
import type { SyncItem } from "../bindings/SyncItem";
import type { SyncStatus } from "../bindings/SyncStatus";
import { Modal } from "../components/Dialog";
import { Icon } from "../components/Icon";
import { MoreMenu } from "../components/MoreMenu";
import { timeAgo } from "../lib/format";
import { keys, queryClient, useProjects, useSyncStatus } from "../store/queries";
import { useNav } from "../store/nav";
import { toastError, useToasts } from "../store/toast";
import { useUi } from "../store/ui";

const OS: Record<string, string> = {
  windows: "Windows",
  macos: "macOS",
  linux: "Linux",
  android: "Android",
  ios: "iOS",
};

export const osName = (p: string) => OS[p] ?? (p ? p[0].toUpperCase() + p.slice(1) : "Device");

function apply(s: SyncStatus) {
  queryClient.setQueryData(keys.sync, s);
}

async function run(f: () => Promise<SyncStatus>): Promise<boolean> {
  try {
    apply(await f());
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

/** "2m ago", "yesterday, 10:42" or "on 5 Dec", to follow "Synced". */
function when(ms: number): string {
  const t = timeAgo(ms);
  if (t === "Just now") return "just now";
  if (t.startsWith("Yesterday")) return `y${t.slice(1)}`;
  return t.endsWith("ago") ? t : `on ${t}`;
}

function deviceLine(d: SyncDevice): string {
  const where = d.online ? "On this network" : "Not on this network";
  const synced = d.last_sync_at
    ? `${d.online ? "Synced" : "Last synced"} ${when(d.last_sync_at)}`
    : "Not synced yet";
  return `${osName(d.platform)} · ${where} · ${synced}`;
}

function lastLine(s: SyncStatus): string | null {
  const l = s.last;
  if (!l) return null;
  const at = new Date(l.at).toLocaleString(undefined, { weekday: "short", hour: "2-digit", minute: "2-digit" });
  const parts = [`${at} with ${l.device}`, `${l.received} changes in, ${l.sent} out`];
  if (l.files) parts.push(l.files === 1 ? "1 file" : `${l.files} files`);
  return [...parts, ...l.notes].join(" · ");
}

/** "Its clock is 5 min ahead of this one…", when the two disagree. */
export function clockLine(ms: number): string {
  const min = Math.round(Math.abs(ms) / 60_000);
  const size = min >= 120 ? `${Math.round(min / 60)} hours` : min <= 1 ? "a minute" : `${min} min`;
  return `Its clock is ${size} ${ms > 0 ? "ahead of" : "behind"} this one. When both change the same thing while apart, the wrong edit may be kept. Turn on automatic time on both.`;
}

const KIND: Record<string, string> = { task: "Task", note: "Note", epic: "Epic", release: "Release", project: "Project" };

/** Opens what a sync brought in; a task can open on its History tab. */
export function openSyncItem(i: SyncItem, history = false) {
  const ui = useUi.getState();
  const go = useNav.getState().go;
  ui.closeSettings();
  if (i.kind === "task") {
    if (history) ui.setHistoryFor(i.id);
    go({ name: "ticket", id: i.id });
  } else if (i.kind === "note") go({ name: "notes" });
  else if (i.kind === "epic" && i.project_id) go({ name: "project", id: i.project_id, view: "epics", epicId: i.id });
  else if (i.kind === "release" && i.project_id)
    go({ name: "project", id: i.project_id, view: "releases", releaseId: i.id });
  else if (i.kind === "project") go({ name: "project", id: i.id, view: "overview" });
}

function LastSyncCard({ s }: { s: SyncStatus }) {
  const l = s.last;
  const line = lastLine(s);
  if (!l || !line) return null;
  const sameSync = l.changes_at === l.at;
  return (
    <section className="card card-pad stack-12" aria-labelledby="sync-last-title">
      <div>
        <h2 id="sync-last-title" className="card-title" style={{ marginBottom: 6 }}>
          Last sync
        </h2>
        <div className="muted">{line}</div>
      </div>
      {l.clashes.length > 0 && (
        <div className="callout callout-warn sync-callout" role="status">
          <b>Changed on both devices.</b> For each, the later edit was kept. The other version is in the task&apos;s
          History, with Use this version.
          <ul className="sync-items">
            {l.clashes.map((c) => (
              <li key={c.task.id}>
                <button type="button" className="link-btn" onClick={() => openSyncItem(c.task, true)}>
                  {c.task.label}
                </button>{" "}
                <span className="muted">({c.fields.join(", ")})</span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {l.changes.length > 0 && (
        <div>
          <h3 className="sync-sub">
            {sameSync ? "What came in" : `What came in from ${l.changes_from}, ${when(l.changes_at)}`}
          </h3>
          <ul className="sync-items">
            {l.changes.map((i) => (
              <li key={`${i.kind}-${i.id}`}>
                <span className="chip chip-line chip-xs">{KIND[i.kind] ?? i.kind}</span>{" "}
                {i.deleted ? (
                  <span className="muted">
                    <del>{i.label}</del> deleted
                  </span>
                ) : (
                  <button type="button" className="link-btn" onClick={() => openSyncItem(i)}>
                    {i.label}
                  </button>
                )}
              </li>
            ))}
          </ul>
          {l.more > 0 && <div className="row-hint">and {l.more} more</div>}
        </div>
      )}
    </section>
  );
}

async function copyDiagnostics() {
  try {
    const text = await api.syncDiagnostics();
    await navigator.clipboard.writeText(text);
    useToasts.getState().push("info", "Sync report copied. It has no codes, keys or task data.");
  } catch (e) {
    toastError(e);
  }
}

/** This computer's name, address and port. A fixed port helps networks where discovery is blocked. */
function ThisComputerCard({ s, onRename }: { s: SyncStatus; onRename: () => void }) {
  const [fixed, setFixed] = useState(s.fixed_port !== null);
  const [port, setPort] = useState(String(s.fixed_port ?? 23645));
  const [busy, setBusy] = useState(false);
  const n = Number(port);
  const valid = Number.isInteger(n) && n >= 1024 && n <= 32767;

  async function save(p: number | null) {
    setBusy(true);
    const ok = await run(() => api.syncSetPort(p));
    setBusy(false);
    if (ok) useToasts.getState().push("info", p === null ? "Sync picks a free port" : `Sync listens on port ${p}`);
  }

  return (
    <section className="card" aria-labelledby="sync-self-title">
      <div className="card-head">
        <h2 id="sync-self-title" className="card-title">
          This computer
        </h2>
        <button type="button" className="btn btn-sm" style={{ marginLeft: "auto" }} onClick={() => void copyDiagnostics()}>
          Copy diagnostics
        </button>
      </div>
      <div className="row sync-name">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ fontWeight: 500 }}>Name</div>
          <div className="row-hint">Other devices show this name.</div>
        </div>
        <b>{s.device_name}</b>
        <button type="button" className="icon-btn" aria-label="Rename this computer" title="Rename" onClick={onRename}>
          <Icon name="pencil" small />
        </button>
      </div>
      <div className="row">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ fontWeight: 500 }}>Address</div>
          <div className="row-hint">
            If devices can&apos;t find each other, type this on the other one under Join a device › Connect by address.
          </div>
        </div>
        <div className="sync-addresses mono">
          {s.addresses.length ? s.addresses.map((a) => <div key={a}>{a}</div>) : <span className="muted">None found</span>}
        </div>
      </div>
      <div className="row sync-port">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div id="sync-port-label" style={{ fontWeight: 500 }}>
            Port
          </div>
          <div className="row-hint">
            {fixed
              ? "Stays the same, so a typed-in address keeps working. Ports Windows, Linux or common programs use are refused, and a port already in use is never taken. Allow it in your firewall."
              : "The system picks a port no other program is using, each time sync starts. Fine when devices find each other."}
          </div>
        </div>
        <div className="seg" role="group" aria-labelledby="sync-port-label">
          <button
            type="button"
            className={fixed ? undefined : "on"}
            aria-pressed={!fixed}
            disabled={busy}
            onClick={() => {
              setFixed(false);
              if (s.fixed_port !== null) void save(null);
            }}
          >
            Any free port
          </button>
          <button type="button" className={fixed ? "on" : undefined} aria-pressed={fixed} disabled={busy} onClick={() => setFixed(true)}>
            Fixed
          </button>
        </div>
      </div>
      {fixed && (
        <form
          className="row sync-port-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (valid) void save(n);
          }}
        >
          <label className="field-label" htmlFor="sync-port">
            Port number
          </label>
          <input
            id="sync-port"
            className="input mono"
            inputMode="numeric"
            style={{ width: 110 }}
            value={port}
            aria-invalid={!valid}
            onChange={(e) => setPort(e.target.value.replace(/\D/g, "").slice(0, 5))}
          />
          <button type="submit" className="btn btn-sm btn-primary" disabled={!valid || busy || n === s.fixed_port}>
            Use this port
          </button>
          {!valid && <span className="row-hint">1024 to 32767</span>}
        </form>
      )}
    </section>
  );
}

/** Renames this computer or a paired device. `null` goes back to the default. */
function NameDialog({
  title,
  initial,
  placeholder,
  hint,
  resetLabel,
  onSave,
  onClose,
}: {
  title: string;
  initial: string;
  placeholder: string;
  hint: string;
  resetLabel: string | null;
  onSave: (name: string | null) => Promise<boolean>;
  onClose: () => void;
}) {
  const [name, setName] = useState(initial);
  const [busy, setBusy] = useState(false);

  async function save(value: string | null) {
    setBusy(true);
    const ok = await onSave(value);
    setBusy(false);
    if (ok) onClose();
  }

  return (
    <Modal
      title={title}
      onClose={onClose}
      width={460}
      footer={
        <>
          {resetLabel && (
            <button type="button" className="btn" disabled={busy} style={{ marginRight: "auto" }} onClick={() => void save(null)}>
              {resetLabel}
            </button>
          )}
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn btn-primary" disabled={busy || !name.trim()} onClick={() => void save(name)}>
            Save
          </button>
        </>
      }
    >
      <form
        className="modal-body stack-12"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) void save(name);
        }}
      >
        <h2 className="modal-title">{title}</h2>
        <div className="field">
          <label className="field-label" htmlFor="sync-name">
            Name
          </label>
          <input
            id="sync-name"
            className="input"
            maxLength={40}
            autoComplete="off"
            placeholder={placeholder}
            data-autofocus=""
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </div>
        <p className="row-hint" style={{ margin: 0 }}>
          {hint}
        </p>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}

/** The address a paired device is tried at when discovery can't find it. */
function AddressDialog({ d, onClose }: { d: SyncDevice; onClose: () => void }) {
  const [address, setAddress] = useState(d.address ?? "");
  const [busy, setBusy] = useState(false);

  async function save(value: string | null) {
    setBusy(true);
    const ok = await run(() => api.syncSetAddress(d.id, value));
    setBusy(false);
    if (ok) onClose();
  }

  return (
    <Modal
      title={`Address of ${d.name}`}
      onClose={onClose}
      width={480}
      footer={
        <>
          {d.address && (
            <button type="button" className="btn" disabled={busy} onClick={() => void save(null)} style={{ marginRight: "auto" }}>
              Clear
            </button>
          )}
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn btn-primary" disabled={busy || !address.trim()} onClick={() => void save(address)}>
            Save
          </button>
        </>
      }
    >
      <form
        className="modal-body stack-12"
        onSubmit={(e) => {
          e.preventDefault();
          if (address.trim()) void save(address);
        }}
      >
        <h2 className="modal-title">Address of {d.name}</h2>
        <p className="muted" style={{ margin: 0 }}>
          Used when this computer can&apos;t find it by itself. On {d.name}, open Settings › Sync › This computer, set a
          fixed port, and type the address shown there.
        </p>
        <div className="field">
          <label className="field-label" htmlFor="sync-address">
            Address
          </label>
          <input
            id="sync-address"
            className="input mono"
            placeholder="192.168.1.20:23645"
            autoComplete="off"
            data-autofocus=""
            value={address}
            onChange={(e) => setAddress(e.target.value)}
          />
        </div>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}

export function SyncTab() {
  const status = useSyncStatus().data;
  const [dialog, setDialog] = useState<"add" | "join" | null>(null);
  const [removing, setRemoving] = useState<SyncDevice | null>(null);
  const [addressOf, setAddressOf] = useState<SyncDevice | null>(null);
  const [renaming, setRenaming] = useState<SyncDevice | null>(null);
  const [renamingSelf, setRenamingSelf] = useState(false);
  const [busy, setBusy] = useState(false);
  if (!status) return null;
  const on = status.enabled;

  async function toggle() {
    setBusy(true);
    await run(() => api.syncSetEnabled(!on));
    setBusy(false);
  }

  const reachable = status.devices.some((d) => d.online || d.address);
  const here = status.devices.filter((d) => d.online).length;
  const away = status.devices.filter((d) => !d.online && !d.problem && !d.address).length;

  return (
    <div className="split">
      <div className="split-main">
        <section className="card" aria-labelledby="sync-on-title">
          <div className="row">
            <div>
              <div id="sync-on-title" style={{ fontWeight: 600 }}>
                Sync with my devices
              </div>
              <div className="row-hint">
                {on
                  ? "On. Paired devices on this network sync within seconds. Private networks only: nothing goes to the internet."
                  : "Off. NexTaskSpace uses no network at all."}
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={on}
              aria-labelledby="sync-on-title"
              className={on ? "toggle on" : "toggle"}
              disabled={busy}
              onClick={() => void toggle()}
            />
          </div>
        </section>

        {on && status.error && (
          <div className="callout callout-warn sync-callout" role="status">
            {status.error}
          </div>
        )}

        {on && (
          <section className="card" aria-labelledby="sync-devices-title">
            <div className="card-head">
              <h2 id="sync-devices-title" className="card-title">
                Devices
              </h2>
              {status.devices.length > 1 && (
                <span className="muted sync-count">
                  {here} of {status.devices.length} here
                </span>
              )}
              <button
                type="button"
                className="btn btn-sm btn-primary"
                style={{ marginLeft: "auto" }}
                disabled={!reachable}
                title={reachable ? "Sync now" : "No paired device on this network"}
                onClick={() =>
                  void run(api.syncNow).then(
                    (ok) => ok && useToasts.getState().push("info", "Syncing with devices on this network"),
                  )
                }
              >
                Sync now
              </button>
            </div>
            {status.devices.length === 0 && (
              <div className="row">
                <div className="row-hint">
                  No devices yet. Choose Add a device here, then Join a device on the other computer.
                </div>
              </div>
            )}
            {status.devices.map((d) => (
              <div key={d.id} className="row sync-device">
                <span
                  className={d.problem || d.clock_off_ms !== null ? "dot sync-dot warn" : d.online ? "dot sync-dot on" : "dot sync-dot"}
                  aria-hidden="true"
                />
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontWeight: 500 }}>
                    {d.name}
                    {d.renamed && <span className="muted sync-own-name"> ({d.own_name})</span>}
                  </div>
                  <div className="row-hint">
                    {deviceLine(d)}
                    {d.address && ` · ${d.address}`}
                  </div>
                  {d.problem && <div className="sync-problem">{d.problem}</div>}
                  {d.clock_off_ms !== null && <div className="sync-problem">{clockLine(d.clock_off_ms)}</div>}
                </div>
                <MoreMenu
                  label={`More actions for ${d.name}`}
                  small
                  items={[
                    { label: "Rename…", run: () => setRenaming(d) },
                    { label: d.address ? "Change address…" : "Set address…", run: () => setAddressOf(d) },
                    { label: "Remove…", run: () => setRemoving(d), danger: true },
                  ]}
                />
              </div>
            ))}
            {away > 0 && (
              <div className="row">
                <div className="row-hint">
                  {away === 1 ? "A device that is away" : "Devices that are away"} (off, asleep or on another network)
                  catch up when they&apos;re back. If one is on but never shows here, your network may block discovery:
                  choose Set address in its menu.
                </div>
              </div>
            )}
            <div className="row sync-add">
              <button type="button" className="btn btn-sm" onClick={() => setDialog("add")}>
                + Add a device
              </button>
              <button type="button" className="btn btn-sm" onClick={() => setDialog("join")}>
                Join a device
              </button>
            </div>
          </section>
        )}

        {on && <LastSyncCard s={status} />}
        {on && <ThisComputerCard s={status} onRename={() => setRenamingSelf(true)} />}
      </div>
      <aside className="split-aside">
        <section className="card card-pad stack-12 sync-how" aria-labelledby="sync-how-title">
          <h2 id="sync-how-title" className="card-title">
            How it works
          </h2>
          <p>
            <b>Only your devices.</b> A computer joins with a one-time code. Everything is encrypted with your pairing
            key.
          </p>
          <p>
            <b>Only this network.</b> Nothing goes to the internet. Sync listens only while it is on, and only answers
            private networks.
          </p>
          <p>
            <b>Both edits survive.</b> Changes to different fields of a task are merged. For the same field, the later
            edit wins, and the other stays in the task&apos;s History, where Use this version brings it back.
          </p>
          <p>
            <b>Can&apos;t find each other?</b> Some networks block discovery. Set a fixed port and connect by address,
            or use Copy diagnostics under This computer to see what&apos;s wrong.
          </p>
          <p>
            <b>Same on every device.</b> Tasks, projects, notes, board columns and History. Your backups and settings
            stay per device.
          </p>
        </section>
      </aside>

      {dialog === "add" && <AddDeviceDialog status={status} onClose={() => setDialog(null)} />}
      {dialog === "join" && <JoinDeviceDialog status={status} onClose={() => setDialog(null)} />}
      {addressOf && <AddressDialog d={addressOf} onClose={() => setAddressOf(null)} />}
      {renaming && (
        <NameDialog
          title={`Rename ${renaming.name}`}
          initial={renaming.renamed ? renaming.name : ""}
          placeholder={renaming.own_name}
          hint={`Shown on this computer only. ${renaming.own_name} keeps its own name.`}
          resetLabel={renaming.renamed ? `Use “${renaming.own_name}”` : null}
          onSave={(name) => run(() => api.syncRenameDevice(renaming.id, name))}
          onClose={() => setRenaming(null)}
        />
      )}
      {renamingSelf && (
        <NameDialog
          title="Rename this computer"
          initial={status.device_name}
          placeholder={status.device_name}
          hint="Other devices show this name after their next sync."
          resetLabel="Use the system name"
          onSave={(name) => run(() => api.syncSetDeviceName(name))}
          onClose={() => setRenamingSelf(false)}
        />
      )}
      {removing && (
        <Modal
          title={`Remove ${removing.name}`}
          onClose={() => setRemoving(null)}
          width={460}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setRemoving(null)}>
                Cancel
              </button>
              <button
                type="button"
                className="btn btn-danger"
                onClick={() =>
                  void run(() => api.syncRemoveDevice(removing.id)).then(() => setRemoving(null))
                }
              >
                Remove
              </button>
            </>
          }
        >
          <div className="modal-body">
            <h2 className="modal-title">Remove {removing.name}?</h2>
            <p className="muted" style={{ margin: 0 }}>
              The two computers stop syncing. Nothing is deleted on either one. To sync again, pair them with a new
              code.
            </p>
          </div>
        </Modal>
      )}
    </div>
  );
}

/** "4:52": minutes and seconds left. */
function left(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function useNow(every = 1000): number {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), every);
    return () => clearInterval(t);
  }, [every]);
  return now;
}

/** Shows a one-time code for the other computer to type. */
export function AddDeviceDialog({ status, onClose }: { status: SyncStatus; onClose: () => void }) {
  const now = useNow();
  const [started, setStarted] = useState(false);

  useEffect(() => {
    void run(api.syncStartPairing).then(() => setStarted(true));
  }, []);

  function close() {
    if (status.pairing) void run(api.syncCancelPairing);
    onClose();
  }

  const code = status.pairing;
  const expired = started && !code && !status.paired_with;
  return (
    <Modal
      title="Add a device"
      onClose={close}
      width={520}
      footer={
        status.paired_with ? (
          <button type="button" className="btn btn-primary" onClick={onClose}>
            Done
          </button>
        ) : (
          <>
            {expired && (
              <button type="button" className="btn" onClick={() => void run(api.syncStartPairing)}>
                New code
              </button>
            )}
            <button type="button" className="btn" onClick={close}>
              Cancel
            </button>
          </>
        )
      }
    >
      <div className="modal-body stack-12">
        <h2 className="modal-title">Add a device</h2>
        {status.paired_with ? (
          <p style={{ margin: 0 }} role="status">
            <b>{status.paired_with}</b> is paired. The two computers now sync whenever both are on this network.
          </p>
        ) : (
          <>
            <p className="muted" style={{ margin: 0 }}>
              On the other computer, open <b>Settings › Sync › Join a device</b>, pick <b>{status.device_name}</b> and
              type the code.
            </p>
            <div className="sync-code-box">
              {code ? (
                <>
                  <div className="sync-code mono" aria-label={`Code ${code.code}`}>
                    {code.code}
                  </div>
                  <div className="muted">Works once, for the next {left(code.expires_at - now)}</div>
                </>
              ) : (
                <div className="muted">
                  {expired ? "This code was used or has run out. Show a new one." : "Making a code…"}
                </div>
              )}
            </div>
            {code && (
              <div className="sync-wait muted" role="status">
                <span className="dot sync-dot wait" aria-hidden="true" />
                Waiting for a device on this network…
              </div>
            )}
            {code && status.addresses.length > 0 && (
              <p className="row-hint" style={{ margin: 0 }}>
                Not listed there? Choose Connect by address and type{" "}
                <b className="mono">{status.addresses[0]}</b>
                {status.addresses.length > 1 && ` (or ${status.addresses.slice(1).join(", ")})`}.
              </p>
            )}
            {status.error && (
              <div className="callout callout-warn sync-callout" role="alert">
                {status.error}
              </div>
            )}
            <div className="callout callout-warn sync-callout">
              Windows may ask whether NexTaskSpace can use private networks. Allow it, or the other computer can't
              find this one.
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}

/** Joins a computer that is showing a code. */
export function JoinDeviceDialog({ status, onClose }: { status: SyncStatus; onClose: () => void }) {
  const projects = useProjects().data ?? [];
  const showing = status.nearby.filter((n) => n.pairing);
  const [pick, setPick] = useState<string | null>(null);
  const [code, setCode] = useState("");
  const [mode, setMode] = useState<JoinMode>("merge");
  const [busy, setBusy] = useState(false);
  const [byAddress, setByAddress] = useState(false);
  const [address, setAddress] = useState("");
  const chosen: NearbyDevice | undefined =
    showing.find((n) => n.id === pick) ?? (showing.length === 1 ? showing[0] : undefined);
  const digits = code.replace(/\D/g, "");
  const has = projects.length;
  const target = byAddress ? address.trim() : chosen;
  const ready = !!target && digits.length === 8 && !busy;

  async function join() {
    if (!ready) return;
    setBusy(true);
    const before = new Set(status.devices.map((d) => d.id));
    let paired: string | undefined;
    const ok = await run(async () => {
      const s = byAddress
        ? await api.syncJoinAddress(address, digits, mode)
        : await api.syncJoin(chosen?.id ?? "", digits, mode);
      paired = s.devices.find((d) => !before.has(d.id))?.name ?? chosen?.name;
      return s;
    });
    setBusy(false);
    if (ok) {
      useToasts.getState().push("info", paired ? `Paired with ${paired}` : "Paired");
      onClose();
    }
  }

  return (
    <Modal
      title="Join a device"
      onClose={onClose}
      width={560}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button
            type="button"
            className={mode === "replace" ? "btn btn-danger" : "btn btn-primary"}
            disabled={!ready}
            onClick={() => void join()}
          >
            {busy ? "Joining…" : mode === "replace" ? "Back up and join" : "Join"}
          </button>
        </>
      }
    >
      <form
        className="modal-body stack-12"
        onSubmit={(e) => {
          e.preventDefault();
          void join();
        }}
      >
        <h2 className="modal-title">Join a device</h2>
        {byAddress ? (
          <div className="field">
            <label className="field-label" htmlFor="sync-join-address">
              Address shown on the other computer
            </label>
            <input
              id="sync-join-address"
              className="input mono"
              placeholder="192.168.1.20:23645"
              autoComplete="off"
              value={address}
              onChange={(e) => setAddress(e.target.value)}
            />
            <button type="button" className="link-btn" style={{ alignSelf: "start" }} onClick={() => setByAddress(false)}>
              Pick from devices found instead
            </button>
          </div>
        ) : (
        <fieldset className="sync-fieldset">
          <legend>Found on this network</legend>
          {status.nearby.length === 0 && (
            <p className="muted" style={{ margin: 0 }}>
              Looking… On the other computer, turn on sync and choose Add a device.
            </p>
          )}
          {status.nearby.map((n) => (
            <label key={n.id} className={n.pairing ? (chosen?.id === n.id ? "sync-pick on" : "sync-pick") : "sync-pick off"}>
              <input
                type="radio"
                name="sync-device"
                checked={chosen?.id === n.id}
                disabled={!n.pairing}
                onChange={() => setPick(n.id)}
              />
              <span className="sync-pick-name">{n.name}</span>
              <span className="muted">{n.pairing ? `${osName(n.platform)} · Adding a device` : "Not adding a device"}</span>
            </label>
          ))}
          <button type="button" className="link-btn" style={{ alignSelf: "start" }} onClick={() => setByAddress(true)}>
            Not listed? Connect by address
          </button>
        </fieldset>
        )}
        <div className="field">
          <label className="field-label" htmlFor="sync-code">
            Code
          </label>
          <input
            id="sync-code"
            className="input mono sync-code-input"
            inputMode="numeric"
            autoComplete="off"
            placeholder="0000 0000"
            maxLength={9}
            value={code}
            data-autofocus=""
            onChange={(e) => {
              const d = e.target.value.replace(/\D/g, "").slice(0, 8);
              setCode(d.length > 4 ? `${d.slice(0, 4)} ${d.slice(4)}` : d);
            }}
          />
        </div>
        <fieldset className="sync-fieldset">
          <legend>
            {has ? `This computer already has ${has === 1 ? "1 project" : `${has} projects`}` : "This computer"}
          </legend>
          <label className="sync-mode">
            <input type="radio" name="sync-mode" checked={mode === "merge"} onChange={() => setMode("merge")} />
            <span>
              <b>Merge both</b>
              <span className="row-hint">
                Keep everything from both computers. Clashing task keys get the next free number.
              </span>
            </span>
          </label>
          <label className="sync-mode">
            <input type="radio" name="sync-mode" checked={mode === "replace"} onChange={() => setMode("replace")} />
            <span>
              <b>Use {(!byAddress && chosen?.name) || "the other computer"}'s data</b>
              <span className="row-hint">This computer's data is backed up first, then replaced.</span>
            </span>
          </label>
        </fieldset>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}
