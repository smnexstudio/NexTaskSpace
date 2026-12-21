//! The `ntscli-task --help` text.

pub const USAGE: &str = "ntscli-task: NexTaskSpace from the command line

Read (add --json for JSON):
  ntscli-task projects
  ntscli-task list [--project KEY] [--status S]... [--due overdue|week|has_date|no_date] [--parked] [--limit N]
                  [--due-from YYYY-MM-DD] [--due-to YYYY-MM-DD]
  ntscli-task search \"<text>\" [--project KEY] [--limit N]
  ntscli-task show <KEY>
  ntscli-task history <KEY>
  ntscli-task today
  ntscli-task report [--weeks N] [--project KEY]   Done per week, plan hit rate, on time, oldest open
  ntscli-task labels <PROJECT>

Change:
  ntscli-task capture \"<text>\" [--project KEY]     Into the Inbox; \"PG: title\" picks the project
  ntscli-task add <PROJECT> \"<title>\" [--type T] [--priority P] [--label NAME]... [--due YYYY-MM-DD]
                  [--status S] [--estimate MINUTES] [--description \"<markdown>\"]
  ntscli-task edit <KEY> [--title T] [--priority P] [--type T] [--due YYYY-MM-DD|none]
                  [--estimate MINUTES|none] [--description \"<markdown>\"] [--blocked yes|no] [--parked yes|no]
                  [--epic NAME|none] [--release NAME|none] [--project KEY]
  ntscli-task move <KEY> <status> [--reason \"<text>\"]
  ntscli-task comment <KEY> \"<markdown>\"
  ntscli-task comment-edit <KEY> <n> \"<markdown>\"   Your comment number n, as show lists them
  ntscli-task label <KEY> add|remove <name> [--create]
  ntscli-task plan add|remove <KEY>
  ntscli-task plan reorder <KEY>...
  ntscli-task cancel <KEY> [--reason \"<text>\"]
  ntscli-task archive <KEY>                      Closed tasks to History
  ntscli-task reopen <KEY>                       Back to Backlog
  ntscli-task attach <KEY> <file>

History and activity:
  ntscli-task closed [--project KEY]             Tasks in History
  ntscli-task close-week                         Move every closed task to History now
  ntscli-task activity [--agents] [--limit N]
  ntscli-task undo <activity id>                 Undo an agent's change

Projects, labels, epics and releases:
  ntscli-task project add <KEY> \"<name>\" [--color C] [--description \"<text>\"]
  ntscli-task project edit <KEY> [--name N] [--color C] [--description \"<text>\"]
  ntscli-task project pause|activate|archive|restore <KEY>
  ntscli-task label create <PROJECT> <name> [--color C]
  ntscli-task label rename|color <PROJECT> <name> <new>
  ntscli-task epics <PROJECT>
  ntscli-task epic add <PROJECT> \"<title>\" [--color C] [--description \"<text>\"]
  ntscli-task epic edit|done|reopen <PROJECT> \"<epic>\" [--title T] [--color C] [--description D] [--status active|done]
  ntscli-task releases <PROJECT>
  ntscli-task release show|ship <PROJECT> \"<release>\"
  ntscli-task release add <PROJECT> \"<name>\" [--due YYYY-MM-DD]
  ntscli-task release edit <PROJECT> \"<release>\" [--name N] [--due D|none] [--status planned|in_progress|shipped]
                  [--notes \"<text>\"] [--add-check \"<item>\"]... [--check N]... [--uncheck N]...
  Colours: indigo, teal, rust, blue, amber, purple, red, graphite, or #RRGGBB.

Notes:
  ntscli-task notes
  ntscli-task note show|archive|restore <note>   A note is its id from notes, or its title
  ntscli-task note add \"<title>\" [--checklist] [--text \"<text>\"] [--add-item \"<item>\"]... [--color #RRGGBB]
  ntscli-task note edit <note> [--title T] [--text \"<text>\"] [--kind text|checklist] [--add-item \"<item>\"]...
                  [--check N]... [--uncheck N]... [--color #RRGGBB] [--pin yes|no] [--show yes|no]

Data and settings:
  ntscli-task backup                             Back up now
  ntscli-task backups
  ntscli-task export <file> [--format json|csv|markdown] [--project KEY] [--status any|open|done|cancelled]
                  [--descriptions] [--comments] [--history] [--images]
  ntscli-task export-workspace <file.json>
  ntscli-task settings
  ntscli-task settings set <key> <value>

Agents:
  ntscli-task skill init [--for AGENT] [--dir DIR]
                  Install the agent skill into a project (default: this folder). AGENT is one of
                  claude, codex, gemini, cursor, copilot, qwen. Without --for, asks which agent
                  in a terminal, and sets up claude otherwise
  ntscli-task skill show [--for AGENT | --name NAME]
                  Print the skill, to paste into any other agent's instructions; NAME is what
                  that agent records its changes as (default: Agent)
  --agent NAME                 Record changes as this agent (also NTS_AGENT)

Statuses: inbox, backlog, ready (todo), in_progress, review, done, cancelled.
Types: task, bug, feature, chore. Priorities: urgent, high, medium, low.
There is no delete command, and no restore or import: do those in the app.

Options:
  --data-dir DIR   Use another data folder (also NTS_DATA_DIR).
  -h, --help       Show this help.
  -V, --version    Show the version (add --json for JSON).

Exit codes: 0 ok, 1 error, 2 a rule said no (such as the WIP limit, or agents set to read only).";
