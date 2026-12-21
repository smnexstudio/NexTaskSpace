//! The agent skill. It ships inside `ntscli-task`, so installing it needs no
//! network. `ntscli-task skill init --for <agent>` writes it into the project
//! you work on, in the file that agent reads:
//!
//! - Claude Code: `.claude/skills/nextaskspace/SKILL.md`
//! - Cursor: `.cursor/rules/nextaskspace.mdc`
//! - GitHub Copilot: `.github/instructions/nextaskspace.instructions.md`
//! - Codex: a section of `AGENTS.md`
//! - Gemini CLI: a section of `GEMINI.md`
//! - Qwen Code: a section of `QWEN.md`
//!
//! Files of their own are rewritten whole. Shared files (AGENTS.md and the
//! like) belong to the person, so only the part between the NexTaskSpace
//! markers is added or replaced and the rest is kept as it is.
//! `ntscli-task skill show` prints the text for any other agent.

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::models::AgentSetup;

/// How the skill sits in the agent's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placement {
    /// A file that is all ours; `front` is its front matter.
    Own { front: &'static str },
    /// A section between markers in a file the person may also write in.
    Section,
}

/// One agent the skill can be set up for.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    /// What `--for` takes, such as `codex`.
    pub id: &'static str,
    /// The agent's name as people know it, such as `Codex`.
    pub name: &'static str,
    /// The name the agent records its changes under (`--agent`).
    pub agent: &'static str,
    /// Where the skill goes inside a project folder.
    pub path: &'static str,
    /// What to do once the file is there.
    pub next: &'static str,
    placement: Placement,
}

impl Target {
    /// Whether the skill is a section of a file the person may share.
    pub fn is_section(&self) -> bool {
        self.placement == Placement::Section
    }
}

const DESCRIPTION: &str = "Read and update the person's NexTaskSpace tasks with the ntscli-task command line. Use when the person mentions a task key (like PG-45), their tasks, board, backlog, inbox or today's plan, or asks you to create, update, move, comment on, label or plan tasks.";

/// The agents `skill init` knows, in the order Settings lists them.
pub const TARGETS: &[Target] = &[
    Target {
        id: "claude",
        name: "Claude Code",
        agent: "Claude",
        path: ".claude/skills/nextaskspace/SKILL.md",
        next: "Start Claude Code in the project folder and ask about your tasks.",
        placement: Placement::Own {
            front: "---\nname: nextaskspace\ndescription: {description}\n---\n\n",
        },
    },
    Target {
        id: "codex",
        name: "Codex",
        agent: "Codex",
        path: "AGENTS.md",
        next: "Start Codex in the project folder and ask about your tasks.",
        placement: Placement::Section,
    },
    Target {
        id: "gemini",
        name: "Gemini CLI",
        agent: "Gemini",
        path: "GEMINI.md",
        next: "Start Gemini CLI in the project folder and ask about your tasks.",
        placement: Placement::Section,
    },
    Target {
        id: "cursor",
        name: "Cursor",
        agent: "Cursor",
        path: ".cursor/rules/nextaskspace.mdc",
        next: "Open the project folder in Cursor and ask the agent about your tasks.",
        placement: Placement::Own {
            front: "---\ndescription: {description}\nalwaysApply: false\n---\n\n",
        },
    },
    Target {
        id: "copilot",
        name: "GitHub Copilot",
        agent: "Copilot",
        path: ".github/instructions/nextaskspace.instructions.md",
        next: "Open the project folder in VS Code or another IDE with Copilot, and ask Copilot in agent mode about your tasks.",
        placement: Placement::Own {
            front: "---\ndescription: {description}\napplyTo: \"**\"\n---\n\n",
        },
    },
    Target {
        id: "qwen",
        name: "Qwen Code",
        agent: "Qwen",
        path: "QWEN.md",
        next: "Start Qwen Code in the project folder and ask about your tasks.",
        placement: Placement::Section,
    },
];

/// The agent `skill init` sets up when `--for` is left out.
pub const DEFAULT_TARGET: &str = "claude";

/// The name other agents record their changes under, in `skill show`.
pub const OTHER_AGENT: &str = "Agent";

/// The lines that mark our section in a shared file.
const START: &str = "<!-- nextaskspace:start -->";
const END: &str = "<!-- nextaskspace:end -->";

/// What the skill says, with `{agent}` for the agent's name.
const BODY: &str = r#"# NexTaskSpace tasks with ntscli-task

NexTaskSpace is the person's task tracker on this computer. `ntscli-task` reads and
changes its tasks with the same rules as the app (WIP limit, project cap,
validation). Nothing leaves the computer.

## Always say who you are

Add `--agent "{agent}"` to every command that changes something. The app then
shows your changes as yours, lists them under Agent activity, and lets the
person undo them. Without it they look like the person's own edits.

## Reading

Add `--json` to any read for output you can parse.

```
ntscli-task projects --json                    # projects with open, overdue and blocked counts
ntscli-task list --project PG --json           # open tasks in a project
ntscli-task list --status in_progress --json   # by status; repeat --status for more
ntscli-task list --due overdue --json          # overdue | week | has_date | no_date
ntscli-task list --due-from 2026-12-21 --due-to 2026-12-27 --json   # due in a date range
ntscli-task search "login bug" --json          # find tasks by title or key, any status
ntscli-task show PG-45 --json                  # one task: description, comments, labels
ntscli-task history PG-45 --json               # who changed what, and when
ntscli-task today --json                       # today's focus, due soon, WIP, suggestions
ntscli-task report --weeks 4 --json            # done per week, plan hit rate, on time, oldest open
ntscli-task labels PG --json                   # a project's labels
ntscli-task epics PG --json                    # epics with progress
ntscli-task releases PG --json                 # releases; release show PG "1.0" for one
ntscli-task closed --project PG --json         # tasks in History
ntscli-task activity --agents --json           # recent changes, agents only
ntscli-task notes --json                       # the person's sticky notes
```

## Changing (always with --agent)

```
ntscli-task add PG "Fix login on Safari" --type bug --priority high --label ui --due 2026-12-24 --description "Markdown text" --agent "{agent}"
ntscli-task edit PG-45 --title "New title" --priority urgent --due none --estimate 90 --agent "{agent}"
ntscli-task edit PG-45 --description "Replaces the description, Markdown" --agent "{agent}"
ntscli-task move PG-45 review --agent "{agent}"
ntscli-task comment PG-45 "What I did and why, Markdown" --agent "{agent}"
ntscli-task label PG-45 add ui --agent "{agent}"          # --create makes a new label
ntscli-task plan add PG-45 --agent "{agent}"              # add to today's focus; plan remove takes it out
ntscli-task cancel PG-45 --reason "Duplicate of PG-12" --agent "{agent}"
ntscli-task archive PG-45 --agent "{agent}"               # Done or Cancelled tasks only
ntscli-task capture "PG: Look into slow sync" --agent "{agent}"   # a quick idea into the Inbox
ntscli-task edit PG-45 --epic "Launch" --release "1.0" --agent "{agent}"   # none clears
ntscli-task attach PG-45 ./crash.log --agent "{agent}"
ntscli-task epic add PG "Launch" --agent "{agent}"
ntscli-task release edit PG "1.0" --check 2 --add-check "Write notes" --agent "{agent}"
ntscli-task note edit Shopping --add-item "Milk" --agent "{agent}"
```

`ntscli-task --help` lists every command: projects, labels, epics,
releases, notes, History, backups and exports.

Statuses: inbox, backlog, ready (todo), in_progress, review, done, cancelled.
Types: task, bug, feature, chore. Priorities: urgent, high, medium, low.
Dates are YYYY-MM-DD. Descriptions and comments are Markdown (tables, code,
lists).

## Rules

- There is no delete. Cancel or archive instead, and only when asked.
- Only the person can undo, edit comments or change settings.
- Change projects, epics, releases and notes only when the person asks.
- Exit code 2 means a rule said no: the WIP limit, the project cap, or the
  person set agents to read only. Tell the person; don't work around it.
- Exit code 1 is an error, such as an unknown task key. The message says why.
- Read a task before changing it, and say what you changed afterwards.
- Comment on a task when you finish work on it, with what you did.
"#;

/// The skill as Claude Code reads it, front matter and all.
pub fn claude_skill() -> String {
    text(&TARGETS[0])
}

/// Finds an agent by its `--for` name, ignoring case.
pub fn target(id: &str) -> AppResult<&'static Target> {
    let id = id.trim().to_ascii_lowercase();
    TARGETS.iter().find(|t| t.id == id).ok_or_else(|| {
        let names: Vec<&str> = TARGETS.iter().map(|t| t.id).collect();
        AppError::validation(format!(
            "Unknown agent {id}. Use one of: {}. For any other agent, use ntscli-task skill show.",
            names.join(", ")
        ))
    })
}

/// The skill for one agent, as it goes into that agent's file.
pub fn text(t: &Target) -> String {
    let body = BODY.replace("{agent}", t.agent);
    match t.placement {
        Placement::Own { front } => {
            format!("{}{body}", front.replace("{description}", DESCRIPTION))
        }
        Placement::Section => body,
    }
}

/// The skill for an agent `skill init` doesn't know, to paste into its
/// instructions. It records changes as "Agent".
pub fn other_text() -> String {
    BODY.replace("{agent}", OTHER_AGENT)
}

/// The skill for an agent `skill init` doesn't know, recording its changes
/// under `name`. The name ends up inside a quoted shell argument, so it is
/// 1 to 40 characters (the `--agent` rule) without quotes, backslashes, `$`
/// or backticks.
pub fn named_text(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(AppError::validation(
            "The agent's name is 1 to 40 characters",
        ));
    }
    if name
        .chars()
        .any(|c| c.is_control() || matches!(c, '"' | '\'' | '\\' | '$' | '`'))
    {
        return Err(AppError::validation(
            "The agent's name can't have quotes, backslashes, $ or backticks",
        ));
    }
    Ok(BODY.replace("{agent}", name))
}

/// Every agent for Settings › Agents, then "other" for any agent not listed.
pub fn setups() -> Vec<AgentSetup> {
    let mut all: Vec<AgentSetup> = TARGETS
        .iter()
        .map(|t| AgentSetup {
            id: t.id.into(),
            name: t.name.into(),
            agent: t.agent.into(),
            // Always with --for: without it, a terminal asks which agent.
            command: format!("ntscli-task skill init --for {}", t.id),
            file: t.path.into(),
            shared: t.is_section(),
            next: t.next.into(),
            text: text(t),
        })
        .collect();
    all.push(AgentSetup {
        id: "other".into(),
        name: "Another agent".into(),
        agent: OTHER_AGENT.into(),
        command: "ntscli-task skill show".into(),
        file: String::new(),
        shared: false,
        next: "Paste what it prints into the agent's instructions file, such as AGENTS.md.".into(),
        text: other_text(),
    });
    all
}

/// Writes the skill for `t` into `project`. Returns the file and whether the
/// skill is new there (false when it was already there and was updated).
pub fn install(project: &Path, t: &Target) -> AppResult<(PathBuf, bool)> {
    if !project.is_dir() {
        return Err(AppError::validation(format!(
            "{} is not a folder",
            project.display()
        )));
    }
    // Join part by part so the path uses this system's separators.
    let file = t
        .path
        .split('/')
        .fold(project.to_path_buf(), |p, part| p.join(part));
    let old = std::fs::read_to_string(&file).ok();
    let (content, new) = match t.placement {
        Placement::Own { .. } => (text(t), old.is_none()),
        Placement::Section => {
            let section = format!("{START}\n{}\n{END}\n", text(t).trim_end());
            merge(old.as_deref(), &section)
        }
    };
    if old.as_deref() == Some(content.as_str()) {
        return Ok((file, false));
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&file, content)?;
    Ok((file, new))
}

/// Puts `section` into a shared file: in place of an earlier one, or at the
/// end. Returns the file's new text and whether the section is new.
fn merge(old: Option<&str>, section: &str) -> (String, bool) {
    let Some(old) = old.filter(|o| !o.trim().is_empty()) else {
        return (section.to_string(), true);
    };
    if let (Some(a), Some(b)) = (old.find(START), old.find(END))
        && a < b
    {
        let after = &old[b + END.len()..];
        let after = after
            .strip_prefix("\r\n")
            .or_else(|| after.strip_prefix('\n'))
            .unwrap_or(after);
        return (format!("{}{section}{after}", &old[..a]), false);
    }
    let sep = if old.ends_with("\n\n") {
        ""
    } else if old.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    (format!("{old}{sep}{section}"), true)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn installs_into_the_project_and_updates_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let claude = target("claude").unwrap();
        let (file, new) = install(dir.path(), claude).unwrap();
        assert!(new);
        assert!(file.ends_with("SKILL.md"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), claude_skill());
        std::fs::write(&file, "old").unwrap();
        let (_, new) = install(dir.path(), claude).unwrap();
        assert!(!new);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), claude_skill());
        assert!(install(&dir.path().join("missing"), claude).is_err());
    }

    #[test]
    fn the_skill_has_claude_code_front_matter() {
        let skill = claude_skill();
        assert!(skill.starts_with("---\nname: nextaskspace\ndescription: "));
        assert!(skill.contains("--agent \"Claude\""));
        assert!(!skill.contains("{agent}"));
        assert!(!skill.contains("ntscli-task delete"));
    }

    #[test]
    fn each_agent_signs_its_changes_with_its_own_name() {
        for t in TARGETS {
            let s = text(t);
            assert!(s.contains(&format!("--agent \"{}\"", t.agent)), "{}", t.id);
            assert!(!s.contains("{agent}"), "{}", t.id);
            assert!(!s.contains("{description}"), "{}", t.id);
        }
        assert!(text(target("cursor").unwrap()).contains("alwaysApply: false"));
        assert!(text(target("copilot").unwrap()).contains("applyTo: \"**\""));
        assert!(other_text().contains("--agent \"Agent\""));
        assert_eq!(target(" Codex ").unwrap().path, "AGENTS.md");
        assert!(target("clippy").is_err());
    }

    #[test]
    fn keeps_the_rest_of_a_shared_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("AGENTS.md");
        std::fs::write(&file, "# Our project\n\nRun the tests first.").unwrap();
        let codex = target("codex").unwrap();
        let (_, new) = install(dir.path(), codex).unwrap();
        assert!(new);
        let first = std::fs::read_to_string(&file).unwrap();
        assert!(
            first.starts_with(
                "# Our project\n\nRun the tests first.\n\n<!-- nextaskspace:start -->\n"
            )
        );
        assert!(first.ends_with("<!-- nextaskspace:end -->\n"));
        assert!(first.contains("--agent \"Codex\""));

        // The person edits our section and adds more after it; running it
        // again replaces only our part.
        let edited = first.replace("--agent \"Codex\"", "--agent \"Old\"");
        std::fs::write(&file, format!("{edited}\n## Style\nTabs.\n")).unwrap();
        let (_, new) = install(dir.path(), codex).unwrap();
        assert!(!new);
        let second = std::fs::read_to_string(&file).unwrap();
        assert!(
            second.starts_with(
                "# Our project\n\nRun the tests first.\n\n<!-- nextaskspace:start -->\n"
            )
        );
        assert!(second.ends_with("<!-- nextaskspace:end -->\n\n## Style\nTabs.\n"));
        assert!(second.contains("--agent \"Codex\""));
        assert!(!second.contains("--agent \"Old\""));
        assert_eq!(second.matches(START).count(), 1);

        // Running it again changes nothing.
        install(dir.path(), codex).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), second);
    }

    #[test]
    fn creates_missing_folders_and_files() {
        let dir = tempfile::tempdir().unwrap();
        for t in TARGETS {
            let (file, _) = install(dir.path(), t).unwrap();
            assert!(file.is_file(), "{}", t.id);
        }
        assert!(dir.path().join("QWEN.md").is_file());
        assert!(dir.path().join(".cursor/rules/nextaskspace.mdc").is_file());
    }
}
