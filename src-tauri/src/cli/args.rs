//! Reading the command line: flags, positionals and the values they hold.

use super::*;

/// Removes `--flag value` from the arguments and returns the value.
pub(super) fn take_value(args: &mut Vec<String>, flag: &str) -> AppResult<Option<String>> {
    let Some(i) = args.iter().position(|a| a == flag) else {
        return Ok(None);
    };
    if i + 1 >= args.len() {
        return Err(AppError::validation(format!("{flag} needs a value")));
    }
    let v = args.remove(i + 1);
    args.remove(i);
    Ok(Some(v))
}

/// Removes every `--flag value` and returns the values.
pub(super) fn take_all(args: &mut Vec<String>, flag: &str) -> AppResult<Vec<String>> {
    let mut all = Vec::new();
    while let Some(v) = take_value(args, flag)? {
        all.push(v);
    }
    Ok(all)
}

pub(super) fn take_flag(args: &mut Vec<String>, flag: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != flag);
    args.len() != before
}

/// What is left must be exactly the positional arguments.
pub(super) fn positional(args: &[String], names: &[&str]) -> AppResult<Vec<String>> {
    if let Some(unknown) = args.iter().find(|a| a.starts_with("--")) {
        return Err(AppError::validation(format!(
            "Unknown option {unknown}. See ntscli-task --help."
        )));
    }
    if args.len() != names.len() {
        return Err(AppError::validation(format!(
            "Expected {}. See ntscli-task --help.",
            names.join(" ")
        )));
    }
    Ok(args.to_vec())
}

pub(crate) fn parse_status(s: &str) -> AppResult<TicketStatus> {
    let norm = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let norm = match norm.as_str() {
        "ready" => "todo".to_string(),
        "doing" => "in_progress".to_string(),
        _ => norm,
    };
    TicketStatus::parse(&norm)
        .ok_or_else(|| AppError::validation(format!("Unknown status {s}. Use {STATUS_HELP}.")))
}

pub(crate) fn parse_priority(s: &str) -> AppResult<Priority> {
    Priority::parse(&s.to_ascii_lowercase()).ok_or_else(|| {
        AppError::validation(format!(
            "Unknown priority {s}. Use urgent, high, medium or low."
        ))
    })
}

pub(crate) fn parse_type(s: &str) -> AppResult<TicketType> {
    TicketType::parse(&s.to_ascii_lowercase()).ok_or_else(|| {
        AppError::validation(format!(
            "Unknown type {s}. Use task, bug, feature or chore."
        ))
    })
}

pub(super) fn parse_yes_no(flag: &str, s: &str) -> AppResult<bool> {
    match s.to_ascii_lowercase().as_str() {
        "yes" | "true" | "on" | "1" => Ok(true),
        "no" | "false" | "off" | "0" => Ok(false),
        _ => Err(AppError::validation(format!("{flag} is yes or no"))),
    }
}

pub(super) fn parse_minutes(s: &str) -> AppResult<i64> {
    s.trim()
        .parse::<i64>()
        .ok()
        .filter(|m| *m >= 0)
        .ok_or_else(|| AppError::validation(format!("--estimate is minutes, not {s}")))
}

/// "none", "null" or "" clears a value.
pub(super) fn is_none_word(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "" | "none" | "null" | "clear"
    )
}

pub(super) fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
        })
        .unwrap_or_default()
}
