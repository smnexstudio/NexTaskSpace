//! `ntscli-task`, the command-line client, for people, scripts and AI agents. It
//! opens the same database file as the app (WAL mode, busy timeout) and
//! changes tickets through the same services and rules. Changes are recorded
//! as `cli`, or as the agent named with `--agent` (or `NTS_AGENT`), which the
//! app lists under Agent activity with Undo. When the person sets agents to
//! read only, `ntscli-task` refuses changes that name an agent. There is no delete
//! command. `ntscli-task skill init` installs the agent skill into a project.
//!
//! Exit codes: 0 ok, 1 error, 2 a rule rejected the change (WIP limit,
//! agents set to read only, History holds closed tickets only, and the like).

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

mod args;
mod change_cmds;
mod format;
mod more;
mod read_cmds;
mod skill;
#[cfg(test)]
mod tests;
mod usage;

use args::*;
pub(crate) use args::{parse_priority, parse_status, parse_type};
use format::*;
use skill::skill;
pub use usage::USAGE;

use serde_json::{Value, json};

use crate::db::{Db, now_ms, settings};
use crate::error::{AppError, AppResult};
use crate::models::{
    Actor, DueFilter, MoveTicket, NewTicket, Priority, ProjectStatus, TicketFilter, TicketPatch,
    TicketStatus, TicketSummary, TicketType,
};
use crate::richtext;
use crate::services::{
    self, detail, history, labels, projects, query, ticket_history, tickets, today,
};

pub const EXIT_OK: i32 = 0;
pub const EXIT_ERROR: i32 = 1;
pub const EXIT_RULE: i32 = 2;

/// The app's identifier: the name of its data folder inside the system's
/// data folder (see [`data_dir_for`]).
const APP_ID: &str = "com.smnexstudio.nextaskspace";

const STATUS_HELP: &str = "inbox, backlog, ready (todo), in_progress, review, done or cancelled";

/// Entry point of the `ntscli-task` binary.
pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();
    // Ask questions only when a person is at the terminal, never in scripts.
    let stdin = std::io::stdin();
    if stdin.is_terminal() && std::io::stdout().is_terminal() {
        run_asking(&args, &mut out, &mut err, Some(&mut stdin.lock()))
    } else {
        run(&args, &mut out, &mut err)
    }
}

/// Parses the arguments, opens the database and runs one command.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    run_asking(args, out, err, None)
}

/// Like `run`, reading answers from `input` when a command needs them
/// (`skill init` without `--for`). With no input it never asks.
pub fn run_asking(
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
    input: Option<&mut dyn BufRead>,
) -> i32 {
    let mut args = args.to_vec();
    if args.is_empty()
        || args
            .iter()
            .any(|a| a == "-h" || a == "--help" || a == "help")
    {
        let _ = writeln!(out, "{USAGE}");
        return if args.is_empty() { EXIT_ERROR } else { EXIT_OK };
    }
    if args
        .first()
        .is_some_and(|a| a == "--version" || a == "-V" || a == "version")
    {
        let _ = writeln!(out, "{}", version_text(args.iter().any(|a| a == "--json")));
        return EXIT_OK;
    }
    if args.first().is_some_and(|a| a == "skill") {
        return match skill(&args[1..], input, out) {
            Ok(text) => {
                let _ = writeln!(out, "{text}");
                EXIT_OK
            }
            Err(e) => report(err, &e),
        };
    }
    let dir = match take_value(&mut args, "--data-dir") {
        Ok(Some(d)) => PathBuf::from(d),
        Ok(None) => match default_data_dir() {
            Some(d) => d,
            None => {
                let _ = writeln!(
                    err,
                    "ntscli-task: can't find the NexTaskSpace data folder. Use --data-dir."
                );
                return EXIT_ERROR;
            }
        },
        Err(e) => return report(err, &e),
    };
    let file = dir.join("nextaskspace.db");
    if !file.exists() {
        let _ = writeln!(
            err,
            "ntscli-task: no NexTaskSpace database at {}. Open the app once first, or use --data-dir.",
            file.display()
        );
        return EXIT_ERROR;
    }
    let env_agent = std::env::var("NTS_AGENT")
        .ok()
        .filter(|a| !a.trim().is_empty());
    match Db::open(&file) {
        Ok(db) => run_as(&db, Some(&dir), &args, env_agent, out, err),
        Err(e) => report(err, &e),
    }
}

/// Runs one command against an open database.
pub fn run_with(db: &Db, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    run_as(db, None, args, None, out, err)
}

/// Runs one command against an open database whose files are in `data_dir`.
pub fn run_in(
    db: &Db,
    data_dir: &Path,
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    run_as(db, Some(data_dir), args, None, out, err)
}

/// Runs one command; `env_agent` is the agent from NTS_AGENT, if any.
fn run_as(
    db: &Db,
    data_dir: Option<&Path>,
    args: &[String],
    env_agent: Option<String>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match dispatch(db, data_dir, args, env_agent) {
        Ok(text) => {
            let _ = writeln!(out, "{text}");
            EXIT_OK
        }
        Err(e) => report(err, &e),
    }
}

/// `ntscli-task --version`: the version from Cargo.toml, the same one the app
/// shows. Needs no database, so it works before the app has ever been opened.
fn version_text(json: bool) -> String {
    let version = env!("CARGO_PKG_VERSION");
    if json {
        serde_json::json!({ "name": "ntscli-task", "version": version }).to_string()
    } else {
        format!("ntscli-task {version}")
    }
}

fn default_data_dir() -> Option<PathBuf> {
    data_dir_for(std::env::consts::OS, |k| std::env::var_os(k))
}

/// The folder the app keeps its data in on `os`, the same one the app opens:
/// - Windows: `%APPDATA%\<id>`
/// - macOS: `~/Library/Application Support/<id>`
/// - Linux and others: `$XDG_DATA_HOME/<id>`, else `~/.local/share/<id>`
///
/// `NTS_DATA_DIR` overrides it on every system.
fn data_dir_for(os: &str, var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let set = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = set("NTS_DATA_DIR") {
        return Some(d);
    }
    let base = match os {
        "windows" => set("APPDATA")?,
        "macos" => set("HOME")?.join("Library").join("Application Support"),
        // XDG says a relative XDG_DATA_HOME is invalid and must be ignored.
        // (has_root, not is_absolute, so tests on Windows read "/data" right.)
        _ => match set("XDG_DATA_HOME").filter(|d| d.has_root()) {
            Some(d) => d,
            None => set("HOME")?.join(".local").join("share"),
        },
    };
    Some(base.join(APP_ID))
}

/// Exit code for an error: 2 when a rule said no, 1 otherwise.
pub fn exit_code(e: &AppError) -> i32 {
    match e {
        AppError::WipLimit { .. }
        | AppError::Conflict(_)
        | AppError::ProjectCap(_)
        | AppError::Forbidden(_) => EXIT_RULE,
        _ => EXIT_ERROR,
    }
}

fn report(err: &mut dyn Write, e: &AppError) -> i32 {
    let _ = writeln!(err, "ntscli-task: {e}");
    exit_code(e)
}

fn project_id(db: &Db, key: &str) -> AppResult<String> {
    Ok(db
        .read(|c| projects::get_by_key(c, &key.to_ascii_uppercase()))?
        .ok_or_else(|| AppError::NotFound(format!("project {key}")))?
        .id)
}

const OPEN: [TicketStatus; 5] = [
    TicketStatus::Inbox,
    TicketStatus::Backlog,
    TicketStatus::Todo,
    TicketStatus::InProgress,
    TicketStatus::Review,
];

/// Whether a command changes data, which agents may not do when set to read only.
fn changes(cmd: &str, rest: &[String]) -> bool {
    match cmd {
        "add" | "edit" | "move" | "comment" | "comment-edit" | "label" | "plan" | "cancel"
        | "archive" | "reopen" | "capture" | "project" | "epic" | "attach" | "close-week"
        | "undo" => true,
        "release" | "note" => rest.first().is_none_or(|s| s != "show"),
        "settings" => !rest.is_empty(),
        _ => false,
    }
}

/// What the commands in `more` need.
struct Ctx<'a> {
    db: &'a Db,
    actor: Actor,
    /// Who comments are written as: the agent's name, or "me".
    author: String,
    is_agent: bool,
    as_json: bool,
    data_dir: Option<PathBuf>,
}

impl Ctx<'_> {
    /// Agents may not go over the WIP limit; say so in words they can act on.
    fn wip(&self, e: AppError) -> AppError {
        match e {
            e @ AppError::WipLimit { .. } if self.is_agent => AppError::Conflict(format!(
                "{e} Agents can't go over the WIP limit. Ask the person, or move another task out of in_progress first."
            )),
            other => other,
        }
    }

    /// The answer for a changed task: its JSON with --json, otherwise `text`.
    fn done(&self, t: &TicketSummary, text: String) -> AppResult<String> {
        if self.as_json {
            json_text(&ticket_json(t))
        } else {
            Ok(text)
        }
    }
}

fn dispatch(
    db: &Db,
    data_dir: Option<&Path>,
    args: &[String],
    env_agent: Option<String>,
) -> AppResult<String> {
    let (cmd, rest) = args
        .split_first()
        .ok_or_else(|| AppError::validation("No command. See ntscli-task --help."))?;
    let mut rest = rest.to_vec();
    let agent = match take_value(&mut rest, "--agent")?.or(env_agent) {
        Some(a) => {
            let a = a.trim().to_string();
            if a.is_empty() || a.chars().count() > 40 {
                return Err(AppError::validation(
                    "--agent is a name of 1 to 40 characters",
                ));
            }
            Some(a)
        }
        None => None,
    };
    if agent.is_some()
        && let Some(why) = more::person_only(cmd, &rest)
    {
        return Err(AppError::Forbidden(why.into()));
    }
    if agent.is_some() && changes(cmd, &rest) && !db.read(settings::load)?.agents_can_change {
        return Err(AppError::Forbidden(
            "NexTaskSpace is set to read only for agents. The person can allow changes in Settings › Agents.".into(),
        ));
    }
    let actor = agent.clone().map_or(Actor::Cli, Actor::Agent);
    // Comments name the agent; the person's own are "me".
    let author = agent.clone().unwrap_or_else(|| "me".into());
    let as_json = take_flag(&mut rest, "--json");
    let ctx = Ctx {
        db,
        actor: actor.clone(),
        author,
        is_agent: agent.is_some(),
        as_json,
        data_dir: data_dir.map(Path::to_path_buf),
    };
    match cmd.as_str() {
        "projects" => read_cmds::projects(&ctx, rest),
        "list" | "search" => read_cmds::list_or_search(&ctx, cmd, rest),
        "show" => read_cmds::show(&ctx, rest),
        "history" => read_cmds::history(&ctx, rest),
        "today" => read_cmds::today(&ctx, rest),
        "report" => read_cmds::report(&ctx, rest),
        "labels" => read_cmds::labels(&ctx, rest),
        "add" => change_cmds::add(&ctx, rest),
        "edit" => change_cmds::edit(&ctx, rest),
        "move" => change_cmds::move_ticket(&ctx, rest),
        "comment" => change_cmds::comment(&ctx, rest),
        "label"
            if rest
                .first()
                .is_some_and(|s| matches!(s.as_str(), "create" | "rename" | "color")) =>
        {
            more::manage_label(&ctx, rest)
        }
        "label" => change_cmds::label(&ctx, rest),
        "plan" if rest.first().is_some_and(|s| s == "reorder") => {
            more::plan_reorder(&ctx, &rest[1..])
        }
        "plan" => change_cmds::plan(&ctx, rest),
        "cancel" => change_cmds::cancel(&ctx, rest),
        "archive" => change_cmds::archive(&ctx, rest),
        "comment-edit" => more::edit_comment(&ctx, &rest),
        other => more::dispatch(&ctx, other, rest),
    }
}
