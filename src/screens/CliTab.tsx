// Settings › Command line: the ntscli-task commands to copy.
import { useToasts } from "../store/toast";

const COMMANDS: [string, string][] = [
  ['ntscli-task add PG "Fix login" --type bug --priority high --label ui --due 2026-12-24', "Create a task"],
  ["ntscli-task list --project PG --status in_progress --json", "List open tasks (JSON for scripts)"],
  ["ntscli-task show PG-45 --json", "One task with its description and comments"],
  ["ntscli-task move PG-45 review", "Change status (the WIP limit still applies)"],
  ['ntscli-task comment PG-45 "Deployed to staging"', "Add a comment (Markdown)"],
  ["ntscli-task label PG-45 add ui", "Add or remove a project label by name"],
  ['ntscli-task cancel PG-45 --reason "Not needed"', "Cancel with a reason"],
  ["ntscli-task archive PG-45", "Move a Done or Cancelled task to History"],
  ['ntscli-task edit PG-45 --priority urgent --due none', "Change fields; none clears a date or estimate"],
  ['ntscli-task search "login" --json', "Find tasks by title or key, any status"],
  ["ntscli-task today --json", "Today's focus, WIP and suggestions"],
  ["ntscli-task plan add PG-45", "Add to or remove from today's focus"],
  ['ntscli-task capture "PG: Look into slow sync"', "Quick capture into the Inbox"],
  ['ntscli-task edit PG-45 --epic "Launch" --release "1.0"', "Set the epic or release; none clears it"],
  ["ntscli-task attach PG-45 ./crash.log", "Attach a file (up to 25 MB)"],
  ['ntscli-task project add AB "Abacus" --color teal', "Create a project; edit, pause, activate, archive"],
  ['ntscli-task release edit PG "1.0" --check 2', "Releases: show, add, edit, ship and the checklist"],
  ['ntscli-task note add "Shopping" --checklist --add-item Milk', "Sticky notes: add, edit, archive, restore"],
  ["ntscli-task activity --agents", "Recent changes, with ids for ntscli-task undo"],
  ["ntscli-task backup", "Back up now; backups lists them"],
  ["ntscli-task export tickets.csv --comments", "Export JSON, CSV or Markdown (.zip)"],
  ["ntscli-task settings set wip_limit 4", "Show or change settings"],
  ["ntscli-task skill init", "Choose an agent and install its skill into this project folder"],
];

export function CliTab() {
  const toast = useToasts((s) => s.push);
  const copy = (text: string, what: string) => {
    void navigator.clipboard?.writeText(text);
    toast("info", `Copied ${what}`);
  };
  return (
    <div className="stack-12" style={{ maxWidth: 820 }}>
      <section className="card card-pad stack-12" aria-labelledby="cli-cmds">
        <h2 id="cli-cmds" className="card-title">
          Commands
        </h2>
        <p className="muted" style={{ margin: 0, fontSize: 13 }}>
          ntscli-task uses the same database and rules as the app. Its changes show in each task&apos;s History as CLI (or as the agent named with --agent), and
          it can do everything except delete, restore a backup or import. ntscli-task --help lists every command. Exit codes: 0 ok, 1
          error, 2 a rule said no (such as the WIP limit).
        </p>
        <div className="gt" role="table" aria-label="ntscli-task commands">
          {COMMANDS.map(([cmd, what]) => (
            <div key={cmd} className="gt-row" role="row" style={{ ["--cols" as string]: "minmax(0, 1fr) 240px 64px" }}>
              <code role="cell" className="mono gt-full" style={{ fontSize: 12, overflowWrap: "anywhere" }}>
                {cmd}
              </code>
              <span role="cell" className="muted gt-grow" style={{ fontSize: 12 }}>
                {what}
              </span>
              <span role="cell">
                <button type="button" className="btn btn-sm btn-ghost" onClick={() => copy(cmd, "the command")}>
                  Copy
                </button>
              </span>
            </div>
          ))}
        </div>
        <p className="faint" style={{ margin: 0, fontSize: 12 }}>
          The installer can add ntscli-task to your PATH. Otherwise run it from the install folder&apos;s bin directory, or
          point it at another data folder with --data-dir.
        </p>
      </section>
    </div>
  );
}
