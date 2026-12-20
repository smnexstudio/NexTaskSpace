// Export with filters (design GNoteMenuShortcutsExport, part 3): which
// projects, what to include, which statuses and dates, and the format. The
// count updates as you choose, so you see what you'll get before saving.
import { useQuery } from "@tanstack/react-query";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api } from "../api";
import type { ExportDateField } from "../bindings/ExportDateField";
import type { ExportFormat } from "../bindings/ExportFormat";
import type { ExportOptions } from "../bindings/ExportOptions";
import type { ExportStatus } from "../bindings/ExportStatus";
import { PassphraseFields, passphraseProblem } from "../components/PassphraseFields";
import { isoDate } from "../lib/format";
import { useProjects } from "../store/queries";
import { toastError, useToasts } from "../store/toast";

export type Period = "all" | "day" | "range" | "week" | "30d";

const PERIODS: { id: Period; label: string }[] = [
  { id: "all", label: "All time" },
  { id: "day", label: "One day" },
  { id: "range", label: "Range" },
  { id: "week", label: "This week" },
  { id: "30d", label: "Last 30 days" },
];

/** Status decides what the dates mean: closed tasks by when they were closed, the rest by any activity. */
export function dateFieldFor(status: ExportStatus): ExportDateField {
  return status === "done" || status === "cancelled" ? "done" : "all";
}

const PERIOD_WORD: Record<Period, string> = { all: "", day: "on", range: "from", week: "this week", "30d": "in the last 30 days" };

const STATUSES: { id: ExportStatus; label: string }[] = [
  { id: "any", label: "Any" },
  { id: "open", label: "Open" },
  { id: "done", label: "Done" },
  { id: "cancelled", label: "Cancelled" },
];

const FORMATS: { id: ExportFormat; label: string; hint: string }[] = [
  { id: "json", label: "JSON", hint: "Everything, for scripts and other tools" },
  { id: "csv", label: "CSV", hint: "One row per task, for spreadsheets" },
  { id: "markdown", label: "Markdown", hint: "One file per task, zipped" },
];

const DAY = 86_400_000;

/** Local midnight of a yyyy-mm-dd date, in ms. */
function midnight(day: string): number {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d).getTime();
}

/** The [from, to) range a period covers, in local time. */
export function rangeFor(period: Period, day: string, start: string, end: string, now = new Date()): { from?: number; to?: number } {
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  switch (period) {
    case "all":
      return {};
    case "day":
      return day ? { from: midnight(day), to: midnight(day) + DAY } : {};
    case "range": {
      if (!start || !end) return {};
      const [a, b] = [midnight(start), midnight(end)].sort((x, y) => x - y);
      return { from: a, to: b + DAY };
    }
    case "week": {
      // Weeks start on Monday.
      const monday = today - ((now.getDay() + 6) % 7) * DAY;
      return { from: monday, to: monday + 7 * DAY };
    }
    case "30d":
      return { from: today - 29 * DAY, to: today + DAY };
  }
}

export function ExportCard() {
  const push = useToasts((s) => s.push);
  const projects = useProjects().data ?? [];
  const [projectId, setProjectId] = useState<string>("");
  const [descriptions, setDescriptions] = useState(true);
  const [comments, setComments] = useState(true);
  const [history, setHistory] = useState(false);
  const [images, setImages] = useState(false);
  const [status, setStatus] = useState<ExportStatus>("any");
  const [period, setPeriod] = useState<Period>("all");
  const today = isoDate();
  const [day, setDay] = useState(today);
  const [start, setStart] = useState(today);
  const [end, setEnd] = useState(today);
  const [format, setFormat] = useState<ExportFormat>("csv");
  const [busy, setBusy] = useState(false);
  // Kept out of `options`, which is also the preview's cache key.
  const [pass, setPass] = useState("");
  const [repeat, setRepeat] = useState("");
  const problem = passphraseProblem(pass, repeat);
  const locked = pass !== "" && problem === null;

  const options: ExportOptions = {
    format,
    project_id: projectId || undefined,
    descriptions,
    comments,
    history,
    images,
    status,
    date_field: dateFieldFor(status),
    ...rangeFor(period, day, start, end),
  };
  const preview = useQuery({
    queryKey: ["export-preview", options],
    queryFn: () => api.exportPreview(options),
  });
  const n = preview.data?.tickets;
  const zipped = format === "markdown" || images || locked;
  const ext = zipped ? "zip" : format;

  async function run() {
    const path = await saveDialog({
      title: "Export",
      defaultPath: `NexTaskSpace-export-${isoDate()}.${ext}`,
      filters: [{ name: zipped ? "Zip" : format.toUpperCase(), extensions: [ext] }],
    });
    if (!path) return;
    setBusy(true);
    try {
      const done = await api.exportData(locked ? { ...options, passphrase: pass } : options, path);
      push("info", `Exported ${done} task${done === 1 ? "" : "s"}${locked ? ", locked with your passphrase" : ""}`);
      setPass("");
      setRepeat("");
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  }

  const check = (label: string, on: boolean, set: (v: boolean) => void, hint?: string) => (
    <label className="export-check">
      <input type="checkbox" className="check" checked={on} onChange={(e) => set(e.target.checked)} />
      <span>{label}</span>
      {hint && <span className="faint">{hint}</span>}
    </label>
  );

  return (
    <section className="card export-card" aria-labelledby="export-title">
      <div className="card-head">
        <h2 id="export-title" className="card-title">
          Export
        </h2>
      </div>
      <div className="export-form">
        <label className="export-label" htmlFor="export-project">
          Projects
        </label>
        <div>
          <select id="export-project" className="input export-select" value={projectId} onChange={(e) => setProjectId(e.target.value)}>
            <option value="">All projects</option>
            {projects.map((p) => (
              <option key={p.project.id} value={p.project.id}>
                {p.project.name} ({p.project.key})
              </option>
            ))}
          </select>
        </div>

        <span className="export-label" id="export-include">
          Include
        </span>
        <div className="export-checks" role="group" aria-labelledby="export-include">
          <label className="export-check">
            <input type="checkbox" className="check" checked disabled />
            <span>Tasks</span>
            <span className="faint">key, title, status, priority, labels, dates</span>
          </label>
          {check("Descriptions", descriptions, setDescriptions)}
          {check("Comments", comments, setComments, "who wrote what, with tables, code and images")}
          {check("History", history, setHistory, "who changed what, and when")}
          {check("Images", images, setImages, "saved as a zip with the image files")}
        </div>

        <span className="export-label" id="export-status">
          Status
        </span>
        <div className="seg" role="radiogroup" aria-labelledby="export-status">
          {STATUSES.map((s) => (
            <button key={s.id} type="button" role="radio" aria-checked={status === s.id} className={status === s.id ? "on" : ""} onClick={() => setStatus(s.id)}>
              {s.label}
            </button>
          ))}
        </div>

        <span className="export-label" id="export-dates">
          Dates
        </span>
        <div className="export-dates">
          <div className="seg" role="radiogroup" aria-labelledby="export-dates">
            {PERIODS.map((p) => (
              <button key={p.id} type="button" role="radio" aria-checked={period === p.id} className={period === p.id ? "on" : ""} onClick={() => setPeriod(p.id)}>
                {p.label}
              </button>
            ))}
          </div>
          {period !== "all" && (
            <div className="export-date-row">
              <span className="faint">
                {status === "done" ? "Done" : status === "cancelled" ? "Cancelled" : "Created, changed or closed"} {PERIOD_WORD[period]}
              </span>
              {period === "day" && (
                <input type="date" className="input export-date" aria-label="Day" value={day} onChange={(e) => setDay(e.target.value)} />
              )}
              {period === "range" && (
                <>
                  <input type="date" className="input export-date" aria-label="From" value={start} onChange={(e) => setStart(e.target.value)} />
                  <span className="faint">to</span>
                  <input type="date" className="input export-date" aria-label="To" value={end} onChange={(e) => setEnd(e.target.value)} />
                </>
              )}
            </div>
          )}
        </div>

        <span className="export-label" id="export-format">
          Format
        </span>
        <div>
          <div className="seg" role="radiogroup" aria-labelledby="export-format">
            {FORMATS.map((f) => (
              <button key={f.id} type="button" role="radio" aria-checked={format === f.id} className={format === f.id ? "on" : ""} title={f.hint} onClick={() => setFormat(f.id)}>
                {f.label}
              </button>
            ))}
          </div>
          <div className="row-hint">{FORMATS.find((f) => f.id === format)?.hint}</div>
        </div>

        <span className="export-label" aria-hidden="true">
          Passphrase
        </span>
        <div>
          <PassphraseFields id="export" pass={pass} repeat={repeat} onPass={setPass} onRepeat={setRepeat} />
        </div>
      </div>
      <div className="export-summary">
        <span className="export-count" role="status" aria-live="polite">
          {n === undefined ? (
            "Counting…"
          ) : (
            <>
              <b>
                {n} task{n === 1 ? "" : "s"}
              </b>
              {n > 0 && ` from ${preview.data?.projects} project${preview.data?.projects === 1 ? "" : "s"}`}
              {` · ${zipped ? "zip" : format.toUpperCase()}${locked ? " · locked" : ""}`}
            </>
          )}
        </span>
        <button type="button" className="btn btn-primary btn-sm" disabled={busy || !n || problem !== null} onClick={() => void run()}>
          {busy ? "Exporting…" : "Export…"}
        </button>
      </div>
    </section>
  );
}
