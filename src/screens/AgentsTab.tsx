// Settings › Agents: AI agents work with NexTaskSpace through the
// ntscli-task command line and a skill installed into the project you work
// on, in the file each agent reads. No server, port or token: nothing
// listens on the network. Agents name themselves with --agent, so their
// changes show here with Undo, and a switch makes them read only.
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api } from "../api";
import type { AgentSetup } from "../bindings/AgentSetup";
import { agentName, timeAgo } from "../lib/format";
import { invalidateData, useRecentActivity, useSettings, useUpdateSettings } from "../store/queries";
import { toastError, useToasts } from "../store/toast";

export const CLI = "ntscli-task";

function useCopy() {
  const push = useToasts((s) => s.push);
  return (text: string, what: string) => {
    void navigator.clipboard?.writeText(text);
    push("info", `Copied ${what}`);
  };
}

/** A command on its own line with a Copy button. */
function Command({ text, what }: { text: string; what: string }) {
  const copy = useCopy();
  return (
    <div className="agent-cmd">
      <code className="mono">{text}</code>
      <button type="button" className="btn btn-sm btn-ghost" aria-label={`Copy ${what}`} onClick={() => copy(text, what)}>
        Copy
      </button>
    </div>
  );
}

export function AgentsTab() {
  return (
    <div className="split">
      <div className="split-main stack-12">
        <SetupCard />
        <PermissionsCard />
      </div>
      <aside className="split-aside">
        <AgentActivityCard />
      </aside>
    </div>
  );
}

function SetupCard() {
  const copy = useCopy();
  const q = useQuery({ queryKey: ["agent-setups"], queryFn: api.agentSetups, staleTime: Infinity });
  const [id, setId] = useState("claude");
  const all = q.data ?? [];
  const setup = all.find((s) => s.id === id) ?? all[0];
  const other = setup?.id === "other";
  return (
    <section className="card card-pad stack-12" aria-labelledby="agent-setup-title">
      <div>
        <h2 id="agent-setup-title" className="card-title">
          Set up {setup && !other ? setup.name : "an agent"}
        </h2>
        <p className="muted" style={{ margin: "4px 0 0", fontSize: 13 }}>
          AI agents use {CLI}. They can never delete, and you can undo their changes.
        </p>
      </div>
      <div className="agent-pick">
        <label htmlFor="agent-pick">Agent</label>
        <select
          id="agent-pick"
          className="filter-select"
          value={setup?.id ?? id}
          disabled={!setup}
          onChange={(e) => setId(e.target.value)}
        >
          {all.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </div>
      {setup && (
        <ol className="agent-steps">
          <li>Open a terminal in your project folder.</li>
          <li>
            <div className="agent-step">
              <Command text={setup.command} what="the command" />
              <div className="row-hint">{whatItWrites(setup)}</div>
            </div>
          </li>
          <li>{setup.next}</li>
        </ol>
      )}
      {setup && (
        <details className="agent-skill">
          <summary>What the skill tells the agent</summary>
          <div className="agent-skill-body">
            <button type="button" className="btn btn-sm" onClick={() => copy(setup.text, "the skill")}>
              Copy skill
            </button>
            <pre className="mono">{setup.text}</pre>
          </div>
        </details>
      )}
    </section>
  );
}

/** One line on what the command does to the project. */
function whatItWrites(s: AgentSetup): string {
  if (s.id === "other") return `Prints the skill. Its changes show as "${s.agent}".`;
  if (s.shared) return `Adds a NexTaskSpace section to ${s.file} and keeps the rest of the file.`;
  return `Writes ${s.file}.`;
}

function PermissionsCard() {
  const settings = useSettings().data;
  const update = useUpdateSettings();
  if (!settings) return null;
  const on = settings.agents_can_change;
  return (
    <section className="card" aria-label="What agents may do">
      <div className="row">
        <div>
          <div id="agents-change-label">Agents can change tasks</div>
          <div className="row-hint">Off means read only.</div>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={on}
          aria-labelledby="agents-change-label"
          className={on ? "toggle on" : "toggle"}
          onClick={() => update.mutate({ agents_can_change: !on }, { onError: toastError })}
        />
      </div>
    </section>
  );
}
function AgentActivityCard() {
  const q = useRecentActivity(10, true);
  const push = useToasts((s) => s.push);

  async function undo(id: string) {
    try {
      await api.undoActivity(id);
      invalidateData();
      push("info", "Undone");
    } catch (e) {
      toastError(e);
    }
  }

  return (
    <section className="card" aria-labelledby="agent-activity-title">
      <div className="card-head">
        <h2 id="agent-activity-title" className="card-title">
          Agent activity
        </h2>
      </div>
      {(q.data ?? []).length === 0 ? (
        <p className="note" style={{ padding: "0 20px 16px" }}>
          Every change an agent makes shows here, and most can be undone.
        </p>
      ) : (
        (q.data ?? []).map((a) => (
          <div key={a.id} className="row" style={{ alignItems: "flex-start" }}>
            <div style={{ minWidth: 0 }}>
              <div style={{ textDecoration: a.undone_at != null ? "line-through" : undefined }}>
                <strong style={{ fontWeight: 600 }}>{agentName(a.actor)}</strong> {a.summary}
              </div>
              <div className="faint" style={{ fontSize: 12 }}>
                {timeAgo(a.ts)}
                {a.undone_at != null && " · undone"}
              </div>
            </div>
            {a.can_undo && (
              <button
                type="button"
                className="btn btn-sm"
                aria-label={`Undo: ${agentName(a.actor)} ${a.summary}`}
                onClick={() => void undo(a.id)}
              >
                Undo
              </button>
            )}
          </div>
        ))
      )}
    </section>
  );
}
