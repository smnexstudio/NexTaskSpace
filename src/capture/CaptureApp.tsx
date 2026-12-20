// Quick capture window: a small, frameless, always-on-top window opened by
// the global shortcut. One line becomes an Inbox ticket. "KEY: title" picks
// the project; otherwise the picker, which starts on the last project used.
import { useEffect, useRef, useState } from "react";
import { api, toApiError } from "../api";
import { useApplyTheme } from "../lib/theme";
import { queryClient, keys, useProjects, useSettings } from "../store/queries";

function parseKey(text: string): string | null {
  const m = /^\s*([A-Za-z][A-Za-z0-9]{1,4})\s*:\s*\S/.exec(text);
  return m ? m[1].toUpperCase() : null;
}

export function CaptureApp() {
  const projectsQ = useProjects();
  const projects = (projectsQ.data ?? []).filter((p) => p.project.status !== "archived");
  // Without the list, a capture still goes to the Inbox of the last project used.
  const loadError = projectsQ.isError ? `Projects couldn't load: ${toApiError(projectsQ.error).message}` : null;
  const settings = useSettings().data;
  useApplyTheme(settings?.theme);
  const [text, setText] = useState("");
  const [projectId, setProjectId] = useState<string>("");
  const [state, setState] = useState<{ kind: "idle" } | { kind: "busy" } | { kind: "done"; key: string } | { kind: "error"; msg: string }>({
    kind: "idle",
  });
  const input = useRef<HTMLInputElement>(null);

  // Default to the last project used, else the first active one.
  useEffect(() => {
    if (projectId || !projects.length) return;
    const last = settings?.quick_capture_project_id;
    const pick = projects.find((p) => p.project.id === last) ?? projects.find((p) => p.project.status === "active") ?? projects[0];
    setProjectId(pick.project.id);
  }, [projects, settings, projectId]);

  // Each time the window is shown: fresh input, fresh project list.
  useEffect(() => {
    const reset = () => {
      setText("");
      setState({ kind: "idle" });
      setProjectId("");
      void queryClient.invalidateQueries({ queryKey: keys.projects });
      void queryClient.invalidateQueries({ queryKey: keys.settings });
      input.current?.focus();
    };
    window.addEventListener("focus", reset);
    input.current?.focus();
    return () => window.removeEventListener("focus", reset);
  }, []);

  const typedKey = parseKey(text);
  const keyProject = typedKey ? projects.find((p) => p.project.key === typedKey) : undefined;

  async function submit() {
    if (!text.trim() || state.kind === "busy") return;
    setState({ kind: "busy" });
    try {
      const t = await api.captureTicket(text, projectId || null);
      setState({ kind: "done", key: t.key });
      setText("");
      setTimeout(() => void api.closeCapture().catch(() => {}), 700);
    } catch (e) {
      setState({ kind: "error", msg: toApiError(e).message });
    }
  }

  return (
    <form
      className="capture"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") void api.closeCapture().catch(() => {});
      }}
    >
      <div className="capture-row" data-tauri-drag-region>
        <span className="brand-mark" aria-hidden="true" data-tauri-drag-region>
          N
        </span>
        <label htmlFor="capture-text" className="sr-only">
          Capture a task
        </label>
        <input
          id="capture-text"
          ref={input}
          className="capture-input"
          placeholder="Capture a task. KEY: title picks a project"
          autoComplete="off"
          maxLength={200}
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            if (state.kind !== "busy") setState({ kind: "idle" });
          }}
        />
      </div>
      <div className="capture-foot">
        <label htmlFor="capture-project" className="sr-only">
          Project
        </label>
        {keyProject ? (
          <span className="chip chip-accent" title="Set by the key you typed">
            <span className="sqs" style={{ background: keyProject.project.color }} />
            {keyProject.project.name}
          </span>
        ) : (
          <select
            id="capture-project"
            className="filter-select"
            value={projectId}
            onChange={(e) => setProjectId(e.target.value)}
            disabled={!projects.length}
          >
            {projects.length === 0 && <option value="">{loadError ? "Projects couldn't load" : "No projects yet"}</option>}
            {projects.map((p) => (
              <option key={p.project.id} value={p.project.id}>
                {p.project.key} · {p.project.name}
                {p.project.status === "paused" ? " (paused)" : ""}
              </option>
            ))}
          </select>
        )}
        <span className="capture-status" role="status" aria-live="polite">
          {state.kind === "done" && <span className="chip chip-ok">Captured {state.key} to Inbox</span>}
          {state.kind === "error" && <span className="chip chip-bad">{state.msg}</span>}
          {state.kind === "idle" && loadError && <span className="chip chip-bad">{loadError}</span>}
          {state.kind === "idle" && !loadError && <span className="faint">Enter to save · Esc to close</span>}
        </span>
        <button type="submit" className="btn btn-sm btn-dark" disabled={!text.trim() || state.kind === "busy"}>
          Capture
        </button>
      </div>
    </form>
  );
}
