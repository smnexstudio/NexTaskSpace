//! Types shared with the frontend. `ts-rs` exports each one to `src/bindings/`
//! when `cargo test` runs (see `.cargo/config.toml`).

mod domain;
pub use domain::*;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Who performed a write. Stored in `activity_log.actor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// The person using the app.
    Me,
    /// An AI agent using ntscli-task with --agent, by the name it gave.
    Agent(String),
    /// The app itself (rollover, scheduled backup, migrations).
    System,
    /// The `wb` command-line tool.
    Cli,
}

impl Actor {
    pub fn as_log_str(&self) -> String {
        match self {
            Actor::Me => "me".into(),
            Actor::Agent(name) => format!("agent:{name}"),
            Actor::System => "system".into(),
            Actor::Cli => "cli".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Theme {
    System,
    Light,
    Dark,
}

/// User settings. Stored one key per row in the `settings` table; any key
/// missing from the table takes the default below.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Settings {
    /// Name shown at the foot of the sidebar. Empty until the user enters it
    /// on the welcome screen: nothing is taken from the operating system.
    pub display_name: String,
    /// True once the first-run welcome screen has been completed.
    pub onboarded: bool,
    pub theme: Theme,
    /// Global limit on tickets in `in_progress` across all projects.
    pub wip_limit: u32,
    /// Number of projects that may be active at once.
    pub active_project_cap: u32,
    pub daily_capacity_minutes: u32,
    pub today_focus_max: u32,
    pub minimize_to_tray: bool,
    pub quick_capture_shortcut: String,
    /// Global shortcut for a new note, from any app.
    pub note_shortcut: String,
    /// In-app shortcuts you changed: action id to keys ("Ctrl+Shift+T").
    /// Actions not listed use their default.
    pub shortcuts: BTreeMap<String, String>,
    pub quick_capture_project_id: Option<String>,
    /// When false, ntscli-task refuses changes from agents (commands run with --agent).
    pub agents_can_change: bool,
    pub backup_dir: Option<String>,
    pub backup_interval_hours: u32,
    pub backup_retention: u32,
    pub backup_include_attachments: bool,
    pub keep_original_images: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            display_name: String::new(),
            onboarded: false,
            theme: Theme::System,
            wip_limit: 3,
            active_project_cap: 3,
            daily_capacity_minutes: 300,
            today_focus_max: 3,
            minimize_to_tray: true,
            quick_capture_shortcut: "Ctrl+Alt+Space".into(),
            note_shortcut: "Ctrl+Alt+N".into(),
            shortcuts: BTreeMap::new(),
            quick_capture_project_id: None,
            agents_can_change: true,
            backup_dir: None,
            backup_interval_hours: 24,
            backup_retention: 10,
            backup_include_attachments: true,
            keep_original_images: false,
        }
    }
}

/// A partial update of [`Settings`]: only the fields present are changed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub onboarded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub theme: Option<Theme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wip_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub active_project_cap: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub daily_capacity_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub today_focus_max: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub minimize_to_tray: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub quick_capture_shortcut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note_shortcut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shortcuts: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agents_can_change: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub backup_interval_hours: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub backup_retention: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub backup_include_attachments: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keep_original_images: Option<bool>,
}

/// One agent in Settings › Agents, and how to set it up in a project.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AgentSetup {
    /// What `ntscli-task skill init --for` takes; "other" for any other agent.
    pub id: String,
    /// The agent as people know it, such as "Codex".
    pub name: String,
    /// The name its changes show under in the app.
    pub agent: String,
    /// The command to run in the project folder.
    pub command: String,
    /// The file it writes, relative to the project; empty for "other".
    pub file: String,
    /// True when the file may hold the person's own text, and only the
    /// NexTaskSpace section of it is changed.
    pub shared: bool,
    /// What to do after running the command.
    pub next: String,
    /// What the skill tells the agent.
    pub text: String,
}

/// Read-only facts about this installation, for Settings › General.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    #[ts(type = "number")]
    pub schema_version: i64,
    pub device_id: String,
    pub data_dir: String,
    pub log_dir: String,
    /// Name of the active sync backend: "none" in local mode.
    pub sync_backend: String,
    /// False where shortcuts from any app can't work (a Linux Wayland session).
    pub global_shortcuts: bool,
}
