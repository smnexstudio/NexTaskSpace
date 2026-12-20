//! `ntscli-task skill init|show`: installs the agent skill into a project.

use super::*;

/// What the person picked in the `skill init` menu.
enum Pick {
    Known(&'static crate::skill::Target),
    Other(String),
}

/// Writes `prompt` and reads one trimmed line. End of input means no answer.
fn ask(input: &mut dyn BufRead, out: &mut dyn Write, prompt: &str) -> AppResult<String> {
    write!(out, "{prompt}")?;
    out.flush()?;
    let mut line = String::new();
    if input.read_line(&mut line)? == 0 {
        writeln!(out)?;
        return Err(AppError::validation("No answer, so nothing was set up."));
    }
    Ok(line.trim().to_string())
}

/// Asks which agent to set up: the known ones by number or `--for` name,
/// or Other, which then asks for the agent's name.
fn pick_agent(input: &mut dyn BufRead, out: &mut dyn Write) -> AppResult<Pick> {
    let targets = crate::skill::TARGETS;
    let other = targets.len() + 1;
    let default = targets
        .iter()
        .position(|t| t.id == crate::skill::DEFAULT_TARGET)
        .unwrap_or(0)
        + 1;
    writeln!(out, "Which agent do you want to set up?")?;
    for (i, t) in targets.iter().enumerate() {
        writeln!(out, "  {}) {}", i + 1, t.name)?;
    }
    writeln!(out, "  {other}) Other")?;
    let mut tries = 0;
    let chosen = loop {
        let answer = ask(input, out, &format!("Choose 1-{other} [{default}]: "))?;
        let lower = answer.to_ascii_lowercase();
        let n = if answer.is_empty() {
            Some(default)
        } else {
            answer.parse::<usize>().ok()
        };
        if let Some(n) = n
            && (1..=targets.len()).contains(&n)
        {
            break Some(&targets[n - 1]);
        }
        if n == Some(other) || lower == "other" {
            break None;
        }
        if let Some(t) = targets.iter().find(|t| t.id == lower) {
            break Some(t);
        }
        tries += 1;
        if tries == 3 {
            return Err(AppError::validation(
                "No agent chosen, so nothing was set up.",
            ));
        }
        writeln!(out, "Type a number from 1 to {other}.")?;
    };
    if let Some(t) = chosen {
        return Ok(Pick::Known(t));
    }
    for _ in 0..3 {
        let name = ask(input, out, "The agent's name: ")?;
        match crate::skill::named_text(&name) {
            Ok(_) => return Ok(Pick::Other(name)),
            Err(e) => writeln!(out, "{e}")?,
        }
    }
    Err(AppError::validation(
        "No agent name, so nothing was set up.",
    ))
}

pub(super) fn skill(
    args: &[String],
    input: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
) -> AppResult<String> {
    let mut rest = args.to_vec();
    match rest.first().map(String::as_str) {
        Some("init" | "install") => {
            rest.remove(0);
            let dir = take_value(&mut rest, "--dir")?;
            let agent = take_value(&mut rest, "--for")?;
            positional(&rest, &[])?;
            let target = match (agent, input) {
                (Some(a), _) => crate::skill::target(&a)?,
                (None, None) => crate::skill::target(crate::skill::DEFAULT_TARGET)?,
                (None, Some(input)) => match pick_agent(input, out)? {
                    Pick::Known(t) => t,
                    Pick::Other(name) => {
                        let text = crate::skill::named_text(&name)?;
                        return Ok(format!(
                            "\n{}\n\nNexTaskSpace has no file of its own for {name}. Paste the text above into {name}'s instructions file (many agents read AGENTS.md), then start a new session. Its changes will show as {name}'s.\nTo print this again: ntscli-task skill show --name \"{name}\"",
                            text.trim_end()
                        ));
                    }
                },
            };
            let dir = match dir {
                Some(d) => PathBuf::from(d),
                None => std::env::current_dir()?,
            };
            let (file, new) = crate::skill::install(&dir, target)?;
            let what = match (target.is_section(), new) {
                (true, true) => "Added the NexTaskSpace section to",
                (true, false) => "Updated the NexTaskSpace section in",
                (false, true) => "Installed the NexTaskSpace skill at",
                (false, false) => "Updated the NexTaskSpace skill at",
            };
            Ok(format!(
                "{what} {}\n{} in this project can now use ntscli-task. {}",
                file.display(),
                target.name,
                if target.id == "claude" {
                    "Start a new session to load it."
                } else {
                    "Start a new session or chat to load it."
                }
            ))
        }
        Some("show") => {
            rest.remove(0);
            let agent = take_value(&mut rest, "--for")?;
            let name = take_value(&mut rest, "--name")?;
            positional(&rest, &[])?;
            let text = match (agent, name) {
                (Some(_), Some(_)) => {
                    return Err(AppError::validation(
                        "Use --for for an agent ntscli-task knows, or --name for any other, not both.",
                    ));
                }
                (Some(a), None) => crate::skill::text(crate::skill::target(&a)?),
                (None, Some(n)) => crate::skill::named_text(&n)?,
                (None, None) => crate::skill::other_text(),
            };
            Ok(text.trim_end().to_string())
        }
        _ => Err(AppError::validation(
            "Use ntscli-task skill init or ntscli-task skill show.",
        )),
    }
}
