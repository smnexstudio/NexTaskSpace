# NexTaskSpace

**A private task tracker for one person with several projects.**

**[Documentation](https://smnexstudio.github.io/nextaskspace/docs/index.html)** ·
[Download](https://github.com/smnexstudio/NexTaskSpace/releases) ·
[Website](https://smnexstudio.github.io/nextaskspace.html)

NexTaskSpace is a desktop app for Windows and Linux. It keeps your projects, tasks and daily plan in a single
database on your own computer. It borrows the useful parts of Jira and Kanban (projects, task keys, a board, epics,
releases) and leaves out what a team tool needs: accounts, permissions and servers.

It is built for individuals, often developers, who juggle a few projects at once and want to start less and finish more.

![Today: your focus tasks, planned time against your daily capacity, and what is overdue or due soon](.github/assets/today.png)

## Why NexTaskSpace?

- **Personal, on purpose.** One person, a few projects. A cap on active projects and a limit on tasks in progress keep
  your workload small.
- **Local-first.** Everything lives in one database on your computer. There are no accounts and no telemetry.
- **Works offline.** The app makes no network calls and opens no port, unless you turn on Sync between your own
  computers.
- **A plan for the day.** Pick a few focus tasks each morning. Unfinished ones carry over.
- **Your terminal and AI agents can use it.** `ntscli-task` reads and changes the same tasks, with JSON output for
  scripts. Every agent change is logged and can be undone.
- **Your data is yours.** Backups are files you own, and you can export to JSON, CSV or Markdown.

## Features

**Projects**

- Several projects, each with a short key (such as `WEB`), a colour and a description.
- Pause, archive and restore projects. New projects past the active-project cap start paused.
- A health chip on each project: On track, Watch or At risk.

**Tasks**

- Numbered task keys such as `WEB-12`.
- Type, priority, estimate (time) and due date; labels; epics and releases.
- Rich-text descriptions and comments, with images pasted in and file attachments.
- A Blocked flag, and a Parking lot for ideas you are not ready to schedule.
- A full change history for every task.

**Daily workflow**

- **Today**: a focus list, suggestions ranked by due date and priority, and planned time against your daily capacity.
- **Quick capture** (`Ctrl+Alt+Space` by default, from any app) drops a thought into the Inbox. Type `KEY: title` to
  pick the project.
- **Boards**: Kanban columns with a WIP limit, plus a Backlog, Notes and a weekly History.
- Light and dark themes, and keyboard shortcuts for most actions (press `?` to see them).

**Command line and agents**

- `ntscli-task` covers everything the app does except delete, restore and import.
- An agent skill for Claude Code, Codex, Gemini CLI, Cursor, Copilot, Qwen and other agents.
- Agents add `--agent NAME` to their changes. Settings › Agents lists them, and most can be undone. There is no
  delete command, and agents cannot move a task past the WIP limit.

**Data**

- Automatic and manual backups. Backups are encrypted with a key kept on your computer.
- Exports to JSON, CSV and Markdown. Any export can be locked with a passphrase (it then becomes an AES-encrypted zip).
- Optional Sync between your own computers on the same private network: encrypted, with no cloud.

**Not included:** sprints, a calendar view, reports or charts, task-to-task links (only a Blocked flag), Git or
pull-request integration, a cloud service, and any team features.

## Screenshots

![The all-projects board: Ready, In progress with its WIP limit, Review and Done this week](.github/assets/board.png)

**The board.** Every active project on one Kanban board, with a WIP limit on In progress.

![A task with a table in its description, labels, a release and comments from an AI agent](.github/assets/task.png)

**A task.** Rich-text descriptions, labels, epics, releases, comments and a full change history.

![Settings › Agents: set up an AI agent with one command, and undo any change it made](.github/assets/agents.png)

**Settings › Agents.** Set up an AI agent with one command. Every change it makes is listed, and you can undo it.

## Install

Download the file for your system from the [Releases page](https://github.com/smnexstudio/NexTaskSpace/releases).
Releases ship a `SHA256SUMS` file you can check your download against.

| System                                    | File                                      |
| ----------------------------------------- | ----------------------------------------- |
| Windows 10 and 11 (64-bit)                | `NexTaskSpace_<version>_x64-setup.exe`  |
| Ubuntu 22.04+, Debian 12+, Linux Mint 21+ | `NexTaskSpace_<version>_amd64.deb`      |
| Fedora 37+, openSUSE Tumbleweed           | `NexTaskSpace-<version>-1.x86_64.rpm`   |
| Other Linux (glibc 2.35+, WebKitGTK 4.1)  | `NexTaskSpace_<version>_amd64.AppImage` |

### Windows

- Run the installer. It installs for your user only and needs no administrator rights.
- The app uses Microsoft Edge WebView2, which Windows 11 and most Windows 10 computers already have. If yours does
  not, the installer downloads it, which needs an internet connection that one time.
- The installer is not code-signed yet, so SmartScreen may show "Windows protected your PC". Choose **More info**,
  then **Run anyway**.
- On the Command-line tool page, tick **Add ntscli-task to PATH for this user** to use it from any terminal.

### Linux

```bash
sudo apt install ./NexTaskSpace_*_amd64.deb         # Ubuntu, Debian, Linux Mint
sudo dnf install ./NexTaskSpace-*.x86_64.rpm        # Fedora
chmod +x NexTaskSpace_*_amd64.AppImage && ./NexTaskSpace_*_amd64.AppImage   # anything else
```

- Needs a 64-bit (x86_64) system with glibc 2.35 or later, GTK 3 and WebKitGTK 4.1. The `.deb` and `.rpm` packages
  install these for you. Older releases such as Ubuntu 20.04 or Debian 11 are not supported.
- The `.deb` and `.rpm` packages put `ntscli-task` in `/usr/bin`. The AppImage includes it too; see the
  [installation guide](https://smnexstudio.github.io/nextaskspace/docs/getting-started/installation.html) for how to
  put it on your PATH.
- **Tray icon:** the app lives in the system tray through AppIndicator. Ubuntu shows it out of the box. On other GNOME
  desktops (such as Fedora Workstation) it stays hidden until you install the *AppIndicator and KStatusNotifierItem
  Support* extension. KDE Plasma, Cinnamon, XFCE and MATE usually show it. Not every distribution or desktop has been
  tested.

### macOS

Not supported. There is no macOS, Android or iPhone version.

## Get started

1. **Launch NexTaskSpace.** A short Welcome screen asks for your name, a theme and three limits. The defaults suit
   most people.
2. **Create your first project.** Choose **Create your first project** in the sidebar and pick a short key.
3. **Create a task.** Press `Ctrl+N`, enter a title, and optionally set a type, priority, estimate and due date.
4. **Use the board.** Drag the task from Ready to In progress to Review to Done.
5. **Plan your day.** On **Today**, add one to three tasks to your focus list.
6. **Look back.** On Monday, finished tasks from the previous week move to **History**.

The [Quick start](https://smnexstudio.github.io/nextaskspace/docs/getting-started/quick-start.html) goes through
each step with screenshots.

## Command line and automation

`ntscli-task` is installed with the app and works on the same data. Add `--json` to any read for machine-readable
output.

```bash
ntscli-task projects                                       # your projects, with counts and health
ntscli-task list --project WEB --status in_progress        # list tasks
ntscli-task add WEB "Fix the login redirect" --type bug --priority high
ntscli-task move WEB-12 review                             # change a task's status
ntscli-task comment WEB-12 "Checked on staging."
```

Run `ntscli-task --help` for every command.

| Variable         | Option             | Purpose                                                     |
| ---------------- | ------------------ | ----------------------------------------------------------- |
| `NTS_DATA_DIR` | `--data-dir DIR` | Work on another data folder, such as a test workspace       |
| `NTS_AGENT`    | `--agent NAME`   | Record changes under this agent's name (1 to 40 characters) |

**AI agents** work through `ntscli-task` and a skill file, not a server. In the project you work on, run:

```bash
ntscli-task skill init
```

In a terminal it asks which agent you use and sets up the matching skill. For example, `ntscli-task skill init --for claude`
sets it up for Claude Code without asking. Settings › Agents has the exact command for each agent.

There is no Git hook integration. See the [command line docs](https://smnexstudio.github.io/nextaskspace/docs/cli/)
and [AI agents docs](https://smnexstudio.github.io/nextaskspace/docs/integrations/) for details.

## Privacy and your data

- **Where it lives:** the database (`nextaskspace.db`), attachments and backup key are in your data folder. Settings
  › General shows the path.
  |         | Data folder                                                                    |
  | ------- | ------------------------------------------------------------------------------ |
  | Windows | `%APPDATA%\com.smnexstudio.nextaskspace\`                                    |
  | Linux   | `~/.local/share/com.smnexstudio.nextaskspace/` (or under `$XDG_DATA_HOME`) |
- **Network:** none. The app makes no network calls and opens no port. The one exception on Windows is the installer
  downloading WebView2 when it is missing. **Sync** is off until you turn it on, and then it talks only to computers
  you paired, on your private network, encrypted. There is no cloud mode.
- **Telemetry:** none, and no accounts.
- **Backups:** Settings › Backup and data. Automatic backups run every 24 hours by default (the newest 10 are kept).
  Restoring shows what a backup contains and saves your current data first. Restoring on another computer asks for
  the backup key.

See the [privacy policy](https://smnexstudio.github.io/nextaskspace-privacy-policy.html).

## Documentation

Full docs: **[smnexstudio.github.io/nextaskspace/docs](https://smnexstudio.github.io/nextaskspace/docs/index.html)**

| Topic              | Page                                                                                                                                                                                                                                                                                      |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Getting started    | [What is NexTaskSpace?](https://smnexstudio.github.io/nextaskspace/docs/getting-started/) · [Install](https://smnexstudio.github.io/nextaskspace/docs/getting-started/installation.html) · [Quick start](https://smnexstudio.github.io/nextaskspace/docs/getting-started/quick-start.html) |
| User guide         | [Overview](https://smnexstudio.github.io/nextaskspace/docs/user-guide/) · [Today](https://smnexstudio.github.io/nextaskspace/docs/user-guide/today.html) · [Settings](https://smnexstudio.github.io/nextaskspace/docs/user-guide/settings.html)                                            |
| Projects and tasks | [Projects](https://smnexstudio.github.io/nextaskspace/docs/user-guide/projects.html) · [Tasks](https://smnexstudio.github.io/nextaskspace/docs/user-guide/tasks.html)                                                                                                                      |
| Boards             | [Boards](https://smnexstudio.github.io/nextaskspace/docs/user-guide/boards.html)                                                                                                                                                                                                           |
| Command line       | [CLI overview](https://smnexstudio.github.io/nextaskspace/docs/cli/) · [Command reference](https://smnexstudio.github.io/nextaskspace/docs/cli/commands.html)                                                                                                                              |
| AI agents          | [AI agents](https://smnexstudio.github.io/nextaskspace/docs/integrations/)                                                                                                                                                                                                                 |
| Backup and restore | [Backups and restore](https://smnexstudio.github.io/nextaskspace/docs/advanced/backup-restore.html)                                                                                                                                                                                        |
| Help               | [FAQ](https://smnexstudio.github.io/nextaskspace/docs/faq/) · [Troubleshooting](https://smnexstudio.github.io/nextaskspace/docs/troubleshooting/)                                                                                                                                          |

## Develop

You need Node.js 22.12 or later, [pnpm](https://pnpm.io/), and the stable Rust toolchain (the code uses Rust edition
2024, so Rust 1.85 or later). Install the
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. On Linux that includes
`libwebkit2gtk-4.1-dev`, `libgtk-3-dev` and `libayatana-appindicator3-dev`. On Windows, use PowerShell, not Git
Bash: Git's own `link` command hides the MSVC linker.

```bash
pnpm install
pnpm tauri dev          # run the app with live reload
pnpm tauri build        # release build: the app, ntscli-task and the installer
```

Checks. CI runs the first six before a release; the browser tests run on your machine only:

```bash
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets    # unit tests, and tests/memory.rs; also regenerates src/bindings/*.ts
cd ..
pnpm test                   # UI tests (Vitest)
pnpm build                  # type-check and bundle the UI
pnpm e2e                    # browser tests: flows, screenshots, every button, faults, memory (see tests/README.md)
```

`scripts/build-installers.ps1` builds the Windows installer and, with Docker, the Linux packages into `installers/`.

### Code layout

| Where | What |
| ----- | ---- |
| `src/screens`, `src/components`, `src/store` | The UI: one file per screen (a project's pages are in `src/screens/project`), shared components, and state |
| `src/bindings` | TypeScript types generated from the Rust types. Do not edit by hand |
| `src-tauri/src/services` | The rules: projects, tickets, boards, epics, releases, History |
| `src-tauri/src/db`, `models`, `migrations` | SQLite access, the data types, and the schema migrations |
| `src-tauri/src/commands` | The Tauri commands the UI calls. Thin: they hand over to `services` |
| `src-tauri/src/cli.rs`, `cli/` | `ntscli-task`: `read_cmds` and `change_cmds` for tasks, `more/` for projects, notes, backups and settings |
| `src-tauri/src/sync` | Sync between devices: `wire` (encrypted channel), `engine` (what changed), `service/` (network and pairing) |
| `src-tauri/src/backup` | Backups, exports and workspace import |
| `tests` | Browser tests: user flows, screenshot comparison, every button, backend faults, frontend memory. See [tests/README.md](tests/README.md) |
| `src/test`, `src-tauri/tests` | Vitest unit and component tests; the Rust memory test (Rust unit tests sit beside their modules) |

Keep files focused: when one grows past about 500 lines, split it by purpose, as `cli/` and `sync/service/` are.

## Contributing

- **Bugs and ideas:** [open an issue](https://github.com/smnexstudio/NexTaskSpace/issues/new). For a bug, say what you
  did, what you expected, what happened, your system, and the app version.
- **Pull requests:** please open an issue first for anything large. Before you submit, run the checks above. They must
  pass, and new behaviour should come with a test.
- There is no formal contribution policy yet.

## FAQ

**Is it free?** It is open source under the Apache License 2.0. Nothing in the repository or the docs mentions a price or a paid tier.

**Does it work offline?** Yes, fully. It needs no internet connection.

**Can I use it without AI agents?** Yes. Agent support is optional, and the app works the same without it.

**Can I use it from the terminal?** Yes, with `ntscli-task`.

**How do I back up my data?** Settings › Backup and data. You can also run `ntscli-task backup`.

**What happens if I uninstall it?** Your data folder (see above) is separate from the app's install folder.
The docs do not yet describe what the uninstaller does with it, so make a backup or an export before you uninstall.

**Is there a Mac version?** No.

## Troubleshooting

- **The Windows installer shows a SmartScreen warning.** The installer is not code-signed yet. Choose **More info**,
  then **Run anyway**.
- **`ntscli-task` is "not found" after installing.** Open a new terminal window so it picks up the updated PATH.
- **No tray icon on Linux.** On GNOME, install the AppIndicator extension.
- **The app does not start on an older Linux.** It needs glibc 2.35 or later and WebKitGTK 4.1.

More fixes are in the [troubleshooting guide](https://smnexstudio.github.io/nextaskspace/docs/troubleshooting/).

## License and credits

NexTaskSpace is licensed under the [Apache License 2.0](LICENSE). Copyright 2026 smnexstudio (see [NOTICE](NOTICE)).
