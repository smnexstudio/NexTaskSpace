// Settings › Backup and data (design GBackup): automatic backups, history
// with restore, exports, restore from a file, and storage on this computer.
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api } from "../api";
import type { BackupInfo } from "../bindings/BackupInfo";
import type { BackupKind } from "../bindings/BackupKind";
import type { ImportMode } from "../bindings/ImportMode";
import type { ImportPlan } from "../bindings/ImportPlan";
import type { RestorePreview } from "../bindings/RestorePreview";
import { Modal } from "../components/Dialog";
import { PassphraseFields, passphraseProblem } from "../components/PassphraseFields";
import { ExportCard } from "./ExportCard";
import { Icon } from "../components/Icon";
import { formatBytes } from "../lib/blobs";
import { isoDate, timeAgo } from "../lib/format";
import { queryClient, keys, useBackups, useSettings, useStorage, useUpdateSettings } from "../store/queries";
import { toastError, useToasts } from "../store/toast";
import { useUi } from "../store/ui";

const KIND: Record<BackupKind, { label: string; cls: string }> = {
  manual: { label: "Manual", cls: "chip chip-accent" },
  auto: { label: "Automatic", cls: "chip" },
  safety: { label: "Before restore", cls: "chip chip-warn" },
};

const FREQUENCIES = [
  { hours: 6, label: "Every 6 hours" },
  { hours: 12, label: "Every 12 hours" },
  { hours: 24, label: "Daily" },
  { hours: 168, label: "Weekly" },
];
const RETENTION = [2, 3, 5, 10];

function when(ms: number): string {
  return new Date(ms).toLocaleString(undefined, {
    weekday: "short",
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function refreshBackups() {
  void queryClient.invalidateQueries({ queryKey: ["backups"] });
}

export function BackupTab() {
  const [preview, setPreview] = useState<RestorePreview | null>(null);

  async function pickAndPreview(path?: string) {
    const chosen =
      path ??
      (await openDialog({
        title: "Restore from a backup",
        filters: [{ name: "NexTaskSpace backup", extensions: ["zip"] }],
      }));
    if (typeof chosen !== "string") return;
    try {
      setPreview(await api.previewRestore(chosen));
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <div className="split">
      <div className="split-main">
        <AutoBackupCard />
        <HistoryCard onRestore={(b) => void pickAndPreview(b.path)} />
      </div>
      <aside className="split-aside">
        <WorkspaceCard />
        <ExportCard />
        <KeyCard />
        <section className="card card-pad" aria-labelledby="restore-title">
          <h2 id="restore-title" className="card-title" style={{ marginBottom: 12 }}>
            Restore
          </h2>
          <div className="dropzone">
            <div style={{ fontWeight: 500 }}>Restore from a backup file</div>
            <div className="muted" style={{ fontSize: 12 }}>
              A NexTaskSpace backup (.zip), from this computer or another one
            </div>
            <button type="button" className="btn btn-sm" onClick={() => void pickAndPreview()}>
              Choose file
            </button>
          </div>
          <p className="note" style={{ marginTop: 10 }}>
            You see what the backup holds before anything changes, and a safety backup of your current data is made
            first.
          </p>
        </section>
        <StorageCard />
      </aside>
      {preview && <RestoreDialog preview={preview} onClose={() => setPreview(null)} />}
    </div>
  );
}

function AutoBackupCard() {
  const settings = useSettings().data;
  const storage = useStorage().data;
  const backups = useBackups().data ?? [];
  const update = useUpdateSettings();
  const push = useToasts((s) => s.push);
  const [busy, setBusy] = useState(false);
  if (!settings) return null;
  const last = backups[0];
  const next = storage?.last_backup_at ? storage.last_backup_at + settings.backup_interval_hours * 3_600_000 : null;

  async function now() {
    setBusy(true);
    try {
      const b = await api.backupNow();
      push("info", `Backup saved (${formatBytes(b.size)})`);
      refreshBackups();
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  }

  async function changeDir() {
    const dir = await openDialog({ directory: true, title: "Choose a backup folder" });
    if (typeof dir !== "string") return;
    try {
      const s = await api.setBackupDir(dir);
      queryClient.setQueryData(keys.settings, s);
      refreshBackups();
    } catch (e) {
      toastError(e);
    }
  }

  async function resetDir() {
    try {
      const s = await api.setBackupDir(null);
      queryClient.setQueryData(keys.settings, s);
      refreshBackups();
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <section className="card" aria-labelledby="auto-title">
      <div className="card-head" style={{ gap: 14, flexWrap: "wrap" }}>
        <span className={last ? "status-icon ok" : "status-icon"} aria-hidden="true">
          <Icon name={last ? "check" : "backup"} />
        </span>
        <div style={{ flex: 1, minWidth: 200 }}>
          <h2 id="auto-title" className="card-title">
            {last ? `Last backup ${timeAgo(last.manifest.created_at).toLowerCase()}` : "No backups yet"}
          </h2>
          <div className="muted" style={{ fontSize: 12, marginTop: 2 }}>
            {last ? `${formatBytes(last.size)} · ${last.manifest.tickets} tasks` : "Make the first one now."}
            {next != null && ` · Next automatic backup ${next <= Date.now() ? "within 10 minutes" : when(next)}`}
          </div>
        </div>
        <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void now()}>
          {busy ? "Backing up…" : "Back up now"}
        </button>
      </div>
      <div className="row">
        <label htmlFor="bk-freq">Automatic backups</label>
        <select
          id="bk-freq"
          className="filter-select"
          value={settings.backup_interval_hours}
          onChange={(e) => update.mutate({ backup_interval_hours: Number(e.target.value) })}
        >
          {FREQUENCIES.map((f) => (
            <option key={f.hours} value={f.hours}>
              {f.label}
            </option>
          ))}
          {!FREQUENCIES.some((f) => f.hours === settings.backup_interval_hours) && (
            <option value={settings.backup_interval_hours}>Every {settings.backup_interval_hours} hours</option>
          )}
        </select>
      </div>
      <div className="row">
        <div>
          <label htmlFor="bk-keep">Keep the last</label>
          <div className="row-hint">Older automatic backups are deleted. Manual ones are kept.</div>
        </div>
        <select
          id="bk-keep"
          className="filter-select"
          value={settings.backup_retention}
          onChange={(e) => update.mutate({ backup_retention: Number(e.target.value) })}
        >
          {RETENTION.map((n) => (
            <option key={n} value={n}>
              {n} backups
            </option>
          ))}
        </select>
      </div>
      <div className="row">
        <div style={{ minWidth: 0 }}>
          <div>Location</div>
          <div className="mono faint path" title={storage?.backup_dir}>
            {storage?.backup_dir ?? ""}
          </div>
        </div>
        <span style={{ display: "inline-flex", gap: 6 }}>
          {settings.backup_dir && (
            <button type="button" className="btn btn-sm btn-ghost" onClick={() => void resetDir()}>
              Use default
            </button>
          )}
          <button type="button" className="btn btn-sm" onClick={() => void changeDir()}>
            Change
          </button>
        </span>
      </div>
      <div className="row">
        <div>
          <div id="bk-att">Include images and attachments</div>
          <div className="row-hint">Pasted screenshots and attached files</div>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={settings.backup_include_attachments}
          aria-labelledby="bk-att"
          className={settings.backup_include_attachments ? "toggle on" : "toggle"}
          onClick={() => update.mutate({ backup_include_attachments: !settings.backup_include_attachments })}
        />
      </div>
    </section>
  );
}

function HistoryCard({ onRestore }: { onRestore: (b: BackupInfo) => void }) {
  const q = useBackups();
  const items = q.data ?? [];
  return (
    <section className="card" style={{ overflow: "hidden" }} aria-labelledby="history-title">
      <div className="card-head">
        <h2 id="history-title" className="card-title">
          Backup history
        </h2>
      </div>
      {items.length === 0 ? (
        <p className="note" style={{ padding: "0 20px 16px" }}>
          Backups you make, and automatic ones, show here.
        </p>
      ) : (
        <div className="tbl-wrap">
          <table className="tbl">
            <thead>
              <tr>
                <th>Date</th>
                <th>Type</th>
                <th className="tbl-opt">Tasks</th>
                <th>Size</th>
                <th style={{ textAlign: "right" }}>
                  <span className="sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {items.map((b) => (
                <tr key={b.path}>
                  <td className="tbl-nowrap" style={{ fontWeight: 500 }}>{when(b.manifest.created_at)}</td>
                  <td>
                    <span className={KIND[b.manifest.kind].cls}>{KIND[b.manifest.kind].label}</span>
                    {b.manifest.encrypted && (
                      <>
                        {" "}
                        <span className="chip" title="Needs the backup key to restore on another computer">
                          Encrypted
                        </span>
                      </>
                    )}
                  </td>
                  <td className="muted mono tbl-opt">{b.manifest.tickets}</td>
                  <td className="muted mono tbl-nowrap">{formatBytes(b.size)}</td>
                  <td className="tbl-actions">
                    <button
                      type="button"
                      className="btn btn-sm"
                      aria-label={`Restore backup from ${when(b.manifest.created_at)}`}
                      onClick={() => onRestore(b)}
                    >
                      Restore
                    </button>{" "}
                    <button
                      type="button"
                      className="btn btn-sm btn-ghost"
                      onClick={() => void api.showInFolder(b.path).catch(toastError)}
                    >
                      Show in folder
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

/** The key that locks backups: shown on request, to keep somewhere safe. */
function KeyCard() {
  const push = useToasts((s) => s.push);
  const [key, setKey] = useState<string | null>(null);

  async function show() {
    try {
      setKey(await api.backupKey());
    } catch (e) {
      toastError(e);
    }
  }

  async function copy() {
    try {
      const k = key ?? (await api.backupKey());
      await navigator.clipboard.writeText(k);
      push("info", "Backup key copied. Keep it somewhere safe, apart from your backups.");
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <section className="card card-pad" aria-labelledby="key-title">
      <h2 id="key-title" className="card-title" style={{ marginBottom: 8 }}>
        Backup key
      </h2>
      <p className="note" style={{ marginTop: 0 }}>
        Backups are encrypted with a key kept on this computer, so a backup file copied elsewhere can't be read
        without it. To restore a backup on another computer, you need this key. Save it somewhere safe, apart from the
        backups; if this computer is lost, the key is lost with it.
      </p>
      {key && (
        <p className="mono" style={{ overflowWrap: "anywhere", userSelect: "all", margin: "10px 0" }} aria-label="Backup key">
          {key}
        </p>
      )}
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 12 }}>
        {!key && (
          <button type="button" className="btn btn-sm" onClick={() => void show()}>
            Show key
          </button>
        )}
        <button type="button" className="btn btn-sm" onClick={() => void copy()}>
          Copy key
        </button>
        {key && (
          <button type="button" className="btn btn-sm btn-ghost" onClick={() => setKey(null)}>
            Hide
          </button>
        )}
      </div>
    </section>
  );
}

/** Export the workspace for another computer, or import one: Merge or Replace. */
function WorkspaceCard() {
  const push = useToasts((s) => s.push);
  const transfer = useUi((s) => s.transfer);
  const [busy, setBusy] = useState(false);
  const [importing, setImporting] = useState<string | null>(null);
  const [pass, setPass] = useState("");
  const [repeat, setRepeat] = useState("");

  async function exportWorkspace() {
    const problem = passphraseProblem(pass, repeat);
    if (problem) {
      push("error", problem);
      return;
    }
    const locked = pass !== "";
    const ext = locked ? "zip" : "json";
    const path = await saveDialog({
      title: "Export workspace",
      defaultPath: `NexTaskSpace-workspace-${isoDate()}.${ext}`,
      filters: [{ name: locked ? "Locked NexTaskSpace workspace" : "NexTaskSpace workspace", extensions: [ext] }],
    });
    if (!path) return;
    setBusy(true);
    try {
      const r = await api.exportWorkspace(path, locked ? pass : null);
      push(
        "info",
        `Exported ${r.tickets} task${r.tickets === 1 ? "" : "s"}` +
          (locked
            ? `, locked with your passphrase (images are inside the zip)`
            : r.images
              ? ` and ${r.images} image${r.images === 1 ? "" : "s"} (zip saved next to it)`
              : ""),
      );
      setPass("");
      setRepeat("");
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  }

  async function chooseImport() {
    const path = await openDialog({
      title: "Import a workspace",
      filters: [{ name: "NexTaskSpace workspace", extensions: ["json", "zip"] }],
    });
    if (typeof path === "string") setImporting(path);
  }

  // Ctrl+Shift+E / Ctrl+Shift+O, or the command palette, land here.
  useEffect(() => {
    if (!transfer) return;
    useUi.getState().requestTransfer(null);
    void (transfer === "export" ? exportWorkspace() : chooseImport());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [transfer]);

  return (
    <section className="card" aria-labelledby="ws-title">
      <div className="card-head">
        <h2 id="ws-title" className="card-title">
          Move to another computer
        </h2>
      </div>
      <div className="row">
        <div>
          <div>Export workspace</div>
          <div className="row-hint">One JSON file with history and labels; images in a zip next to it</div>
        </div>
        <button
          type="button"
          className="btn btn-sm"
          disabled={busy}
          title="Export workspace"
          onClick={() => void exportWorkspace()}
        >
          {busy ? "Exporting…" : "Export"}
        </button>
      </div>
      <details style={{ padding: "0 16px 12px" }}>
        <summary style={{ cursor: "pointer" }}>Lock the export with a passphrase</summary>
        <div style={{ marginTop: 8 }}>
          <PassphraseFields id="ws" pass={pass} repeat={repeat} onPass={setPass} onRepeat={setRepeat} />
        </div>
      </details>
      <div className="row">
        <div>
          <div>Import workspace</div>
          <div className="row-hint">Merge or replace. You see what changes before anything does.</div>
        </div>
        <button
          type="button"
          className="btn btn-sm"
          title="Import a workspace file"
          onClick={() => void chooseImport()}
        >
          Import…
        </button>
      </div>
      {importing && <ImportDialog path={importing} onClose={() => setImporting(null)} />}
    </section>
  );
}

const MODE_HINT: Record<ImportMode, string> = {
  merge: "Adds what is new. Where both sides have a row, the newer change wins.",
  replace: "Makes your data match the file. What the file does not have is deleted (undoable), after a backup.",
};

export function ImportDialog({ path, onClose }: { path: string; onClose: () => void }) {
  const push = useToasts((s) => s.push);
  const [mode, setMode] = useState<ImportMode>("merge");
  const [scope, setScope] = useState<string>("");
  const [plan, setPlan] = useState<ImportPlan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  // A locked export asks for its passphrase before anything is planned.
  const [locked, setLocked] = useState<boolean | null>(null);
  const [passInput, setPassInput] = useState("");
  const [pass, setPass] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const projectId = mode === "replace" && scope ? scope : null;

  useEffect(() => {
    let live = true;
    api
      .workspaceIsLocked(path)
      .then((l) => live && setLocked(l))
      .catch(() => live && setLocked(false));
    return () => {
      live = false;
    };
  }, [path]);

  useEffect(() => {
    if (locked === null || (locked && pass === null)) return;
    let live = true;
    setPlan(null);
    setError(null);
    setTyped("");
    api
      .planImport(path, mode, projectId, pass)
      .then((p) => live && setPlan(p))
      .catch((e: unknown) => live && setError(e instanceof Error ? e.message : String((e as { message?: string })?.message ?? e)));
    return () => {
      live = false;
    };
  }, [path, mode, projectId, locked, pass, attempt]);

  function unlock() {
    if (!passInput) return;
    setPass(passInput);
    setAttempt((n) => n + 1);
  }

  const blocked = !plan || plan.collisions.length > 0;
  const needs = plan?.confirm_text ?? null;
  const confirmed = !needs || typed.trim() === needs;
  const changes = plan?.counts.reduce((n, c) => n + c.new + c.updated + c.removed, 0) ?? 0;

  async function apply() {
    if (blocked || !confirmed || busy) return;
    setBusy(true);
    try {
      const done = await api.applyImport(path, mode, projectId, needs ? typed.trim() : null, pass);
      await queryClient.invalidateQueries();
      push("info", done.backup ? `Imported. Your previous data is saved as ${done.backup.file_name}` : "Imported");
      onClose();
    } catch (e) {
      toastError(e);
      setBusy(false);
    }
  }

  const name = path.split(/[\\/]/).pop();
  return (
    <Modal
      title="Import workspace"
      onClose={busy ? () => {} : onClose}
      width={640}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose} disabled={busy} title="Cancel (Esc)">
            Cancel
          </button>
          <button
            type="button"
            className={mode === "replace" ? "btn btn-danger" : "btn btn-primary"}
            disabled={blocked || !confirmed || busy || changes === 0}
            title="Apply the import"
            onClick={() => void apply()}
          >
            {busy ? "Importing…" : mode === "replace" ? "Back up and replace" : "Apply import"}
          </button>
        </>
      }
    >
      <div
        className="modal-body"
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            void apply();
          }
        }}
      >
        <h2 className="modal-title">Import workspace</h2>
        <p className="mono faint path" title={path} style={{ margin: 0 }}>
          {name}
        </p>
        {locked && !plan && (
          <div className="field" style={{ marginTop: 12 }}>
            <label className="field-label" htmlFor="imp-pass">
              Passphrase
            </label>
            <div style={{ display: "flex", gap: 8 }}>
              <input
                id="imp-pass"
                type="password"
                className="input"
                autoComplete="off"
                spellCheck={false}
                data-autofocus
                value={passInput}
                onChange={(e) => setPassInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.ctrlKey && !e.metaKey) {
                    e.preventDefault();
                    unlock();
                  }
                }}
              />
              <button type="button" className="btn" disabled={!passInput} onClick={unlock}>
                Unlock
              </button>
            </div>
            {error === null && pass === null && (
              <div className="row-hint">This export is locked. Enter the passphrase it was made with.</div>
            )}
          </div>
        )}
        <div className="seg" role="radiogroup" aria-label="Import mode" style={{ marginTop: 12 }}>
          {(["merge", "replace"] as const).map((m) => (
            <button
              key={m}
              type="button"
              role="radio"
              aria-checked={mode === m}
              className={mode === m ? "on" : undefined}
              data-autofocus={m === "merge" ? true : undefined}
              onClick={() => setMode(m)}
            >
              {m === "merge" ? "Merge" : "Replace"}
            </button>
          ))}
        </div>
        <p className="note" style={{ marginTop: 6 }}>
          {MODE_HINT[mode]}
        </p>
        {mode === "replace" && plan && (
          <div className="row" style={{ padding: "4px 0" }}>
            <label htmlFor="imp-scope">Replace</label>
            <select id="imp-scope" className="filter-select" value={scope} onChange={(e) => setScope(e.target.value)}>
              <option value="">All projects</option>
              {plan.file_projects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.key} · {p.name}
                </option>
              ))}
            </select>
          </div>
        )}
        {error && (
          <p className="callout callout-bad" role="alert">
            {error}
          </p>
        )}
        {!plan && !error && (locked === null || !locked || pass !== null) && (
          <p className="note">Checking the file…</p>
        )}
        {plan && plan.collisions.length > 0 && (
          <div className="callout callout-bad" role="alert">
            <strong>The import can't go ahead.</strong> These keys belong to different tasks or projects here. Keys
            are never reused or reassigned, so nothing was changed.
            <ul className="collision-list">
              {plan.collisions.map((c) => (
                <li key={c}>{c}</li>
              ))}
            </ul>
          </div>
        )}
        {plan && plan.collisions.length === 0 && (
          <>
            <table className="tbl" aria-label="What the import changes">
              <thead>
                <tr>
                  <th>&nbsp;</th>
                  <th>New</th>
                  <th>Updated</th>
                  <th>Skipped</th>
                  {mode === "replace" && <th>Removed</th>}
                </tr>
              </thead>
              <tbody>
                {plan.counts.map((c) => (
                  <tr key={c.entity}>
                    <td style={{ fontWeight: 500 }}>{c.entity}</td>
                    <td className="mono">{c.new}</td>
                    <td className="mono">{c.updated}</td>
                    <td className="mono muted">{c.skipped}</td>
                    {mode === "replace" && <td className="mono">{c.removed}</td>}
                  </tr>
                ))}
              </tbody>
            </table>
            {changes === 0 && <p className="note">Nothing to change: you already have everything in this file.</p>}
            <p className="note">
              Exported {when(plan.exported_at)}
              {plan.notes_skipped > 0 && ` · ${plan.notes_skipped} sticky notes are listed in the file but not imported`}
              {plan.missing_images > 0 && ` · ${plan.missing_images} images are missing from the zip`}
            </p>
            {plan.in_progress_after > plan.wip_limit && (
              <p className="callout callout-warn">
                After the import {plan.in_progress_after} tickets are in progress; your limit is {plan.wip_limit}.
              </p>
            )}
            {needs && (
              <div style={{ marginTop: 12 }}>
                <label htmlFor="imp-confirm" style={{ display: "block", marginBottom: 6 }}>
                  A backup is made first. Type <strong>{needs}</strong> to replace.
                </label>
                <input
                  id="imp-confirm"
                  className="input"
                  autoComplete="off"
                  value={typed}
                  onChange={(e) => setTyped(e.target.value)}
                />
              </div>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}

function StorageCard() {
  const s = useStorage().data;
  if (!s) return null;
  const total = Math.max(1, s.db_bytes + s.attachments_bytes);
  const dbPct = (s.db_bytes / total) * 100;
  return (
    <section className="card card-pad" aria-labelledby="storage-meter-title">
      <h2 id="storage-meter-title" className="card-title" style={{ marginBottom: 12 }}>
        Storage on this computer
      </h2>
      <div className="meter" role="img" aria-label={`Tasks ${formatBytes(s.db_bytes)}, images ${formatBytes(s.attachments_bytes)}`}>
        <span style={{ width: `${dbPct}%`, background: "var(--accent)" }} />
        <span style={{ width: `${100 - dbPct}%`, background: "var(--info)" }} />
      </div>
      <div className="meter-legend">
        <span>
          <span className="dot" style={{ background: "var(--accent)" }} /> <strong>{formatBytes(s.db_bytes)}</strong>{" "}
          <span className="muted">tasks and comments</span>
        </span>
        <span>
          <span className="dot" style={{ background: "var(--info)" }} />{" "}
          <strong>{formatBytes(s.attachments_bytes)}</strong>{" "}
          <span className="muted">
            {s.attachments_count} image{s.attachments_count === 1 ? "" : "s"} and files
          </span>
        </span>
      </div>
      <p className="note" style={{ marginTop: 10 }}>
        Backups use {formatBytes(s.backups_bytes)} in {s.backups_count} file{s.backups_count === 1 ? "" : "s"}.
      </p>
    </section>
  );
}

function RestoreDialog({ preview: first, onClose }: { preview: RestorePreview; onClose: () => void }) {
  const push = useToasts((s) => s.push);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState(first);
  const [keyText, setKeyText] = useState("");
  const [checking, setChecking] = useState(false);
  const m = preview.backup.manifest;

  async function checkKey() {
    setChecking(true);
    try {
      setPreview(await api.previewRestore(preview.backup.path, keyText));
    } catch (e) {
      toastError(e);
    } finally {
      setChecking(false);
    }
  }

  async function restore() {
    setBusy(true);
    try {
      const safety = await api.restoreBackup(preview.backup.path, keyText.trim() || null);
      await queryClient.invalidateQueries();
      push("info", `Restored. Your previous data is saved as ${safety.file_name}`);
      onClose();
    } catch (e) {
      toastError(e);
      setBusy(false);
    }
  }

  return (
    <Modal
      title="Restore this backup?"
      onClose={busy ? () => {} : onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-danger"
            data-autofocus
            disabled={busy || preview.problem != null}
            onClick={() => void restore()}
          >
            {busy ? "Restoring…" : "Replace my data"}
          </button>
        </>
      }
    >
      <div className="modal-body">
        <h2 className="modal-title">Restore this backup?</h2>
      <dl className="kv">
        <dt>Backup from</dt>
        <dd>{when(m.created_at)}</dd>
        <dt>Made by</dt>
        <dd>NexTaskSpace {m.app_version}</dd>
        <dt>In the backup</dt>
        <dd>
          {m.projects} projects, {m.tickets} tasks
          {m.includes_attachments ? `, ${m.attachments} attachments` : ", no attachments"}
        </dd>
        <dt>Now</dt>
        <dd>
          {preview.current_projects} projects, {preview.current_tickets} tasks
        </dd>
      </dl>
      {preview.needs_key && (
        <div className="field" style={{ marginTop: 14 }}>
          <label className="field-label" htmlFor="restore-key">
            Backup key
          </label>
          <div style={{ display: "flex", gap: 8 }}>
            <input
              id="restore-key"
              className="input mono"
              value={keyText}
              onChange={(e) => setKeyText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && keyText.trim() && !checking) void checkKey();
              }}
              autoComplete="off"
              spellCheck={false}
              placeholder="64 letters and digits, dashes optional"
            />
            <button
              type="button"
              className="btn"
              disabled={checking || !keyText.trim()}
              onClick={() => void checkKey()}
            >
              Use key
            </button>
          </div>
        </div>
      )}
      {preview.problem ? (
        <p className="callout callout-bad" role="alert" style={{ margin: "14px 0 0" }}>
          {preview.problem}
        </p>
      ) : (
        <p className="callout callout-warn" style={{ margin: "14px 0 0" }}>
          All current projects, tasks and settings are replaced by the backup's. A safety backup of what you have now
          is made first, so you can undo this by restoring it.
        </p>
      )}
      </div>
    </Modal>
  );
}
