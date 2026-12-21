//! Projects, tickets and everything attached to them.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

/// Deserialises a field that may be missing (no change), `null` (clear) or a value.
pub fn double_option<'de, T, D>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

macro_rules! str_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident => $s:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
        #[serde(rename_all = "snake_case")]
        #[ts(export)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $s),+ }
            }
            pub fn parse(s: &str) -> Option<Self> {
                match s { $($s => Some($name::$variant),)+ _ => None }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

str_enum!(ProjectStatus { Active => "active", Paused => "paused", Archived => "archived" });
str_enum!(TicketStatus {
    Inbox => "inbox",
    Backlog => "backlog",
    Todo => "todo",
    InProgress => "in_progress",
    Review => "review",
    Done => "done",
    Cancelled => "cancelled",
});
str_enum!(ReleaseStatus { Planned => "planned", InProgress => "in_progress", Shipped => "shipped" });
str_enum!(NoteKind { Text => "text", Checklist => "checklist" });
str_enum!(EpicStatus { Active => "active", Done => "done" });
str_enum!(Priority { Urgent => "urgent", High => "high", Medium => "medium", Low => "low" });
str_enum!(
    /// Due-date filter. Overdue and Week count open tickets only; Week runs
    /// from today to Sunday.
    DueFilter { Overdue => "overdue", Week => "week", HasDate => "has_date", NoDate => "no_date" }
);
str_enum!(TicketType { Task => "task", Bug => "bug", Feature => "feature", Chore => "chore" });
str_enum!(
    /// Project health, from overdue tickets, days since activity and blocked share.
    HealthLevel { Good => "good", Watch => "watch", AtRisk => "at_risk" }
);

impl TicketStatus {
    /// Done or Cancelled: the work is over, and the weekly close moves the
    /// ticket to History.
    pub fn is_closed(self) -> bool {
        matches!(self, TicketStatus::Done | TicketStatus::Cancelled)
    }
}

impl Priority {
    /// Sort rank: urgent first.
    pub fn rank(self) -> u8 {
        match self {
            Priority::Urgent => 0,
            Priority::High => 1,
            Priority::Medium => 2,
            Priority::Low => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Project {
    pub id: String,
    pub key: String,
    pub name: String,
    pub color: String,
    /// One line under the project name, such as what the app is for.
    pub description: String,
    pub status: ProjectStatus,
    pub next_number: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ProjectWithStats {
    pub project: Project,
    /// Tickets not done, not parked, not in the inbox.
    pub open_count: i64,
    pub overdue_count: i64,
    pub blocked_count: i64,
    pub inbox_count: i64,
    pub parked_count: i64,
    /// Days since any ticket in the project changed (or the project was created).
    pub days_since_activity: i64,
    pub health: HealthLevel,
    /// One line explaining the health level.
    pub health_reason: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct NewProject {
    pub key: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    #[ts(optional)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct ProjectPatch {
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub description: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ProjectCreated {
    pub project: Project,
    /// True when the active-project cap was reached and the project starts paused.
    pub paused_by_cap: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Label {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub color: String,
}

/// A label with the number of tickets that carry it, for the label manager.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct LabelWithCount {
    pub label: Label,
    pub tickets: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Epic {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub color: String,
    pub description: String,
    pub status: EpicStatus,
}

/// Changes to an epic: only the fields present are changed.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct EpicPatch {
    #[serde(default)]
    #[ts(optional)]
    pub title: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub color: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub description: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub status: Option<EpicStatus>,
}

/// An epic with its progress, for the Epics page and the project overview.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct EpicWithStats {
    pub epic: Epic,
    /// Tickets in the epic, parked and inbox ones included.
    pub total: i64,
    pub done: i64,
    pub blocked: i64,
    /// Estimated minutes of the tickets not done yet.
    #[ts(type = "number")]
    pub minutes_left: i64,
}

/// Everything the project Overview page shows.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ProjectOverview {
    pub in_progress: i64,
    /// Global in-progress count and limit, to say how much of the limit is used.
    pub global_in_progress: i64,
    pub wip_limit: u32,
    pub ready: i64,
    #[ts(type = "number")]
    pub ready_minutes: i64,
    pub blocked: i64,
    /// Key of one blocked ticket, to name it on the card.
    pub blocked_example: Option<String>,
    pub done_this_week: i64,
    /// Open tickets of this project past their due date.
    pub overdue: i64,
    /// Open tickets of this project due from today to Sunday.
    pub due_this_week: i64,
    /// The first open ticket by Today's ranking: due first, then priority.
    pub next_action: Option<TicketSummary>,
    pub epics: Vec<EpicWithStats>,
    /// The release that is not shipped yet with the nearest due date.
    pub next_release: Option<ReleaseWithStats>,
    pub activity: Vec<ActivityEntry>,
}

/// One line of a release checklist, such as "Changelog written".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChecklistItem {
    pub text: String,
    pub done: bool,
}

/// A planned version of a project: the tickets that go into it, a due
/// date, a checklist and notes.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Release {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub status: ReleaseStatus,
    pub due_date: Option<String>,
    pub notes: String,
    pub checklist: Vec<ChecklistItem>,
    pub shipped_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct NewRelease {
    pub project_id: String,
    pub name: String,
    #[serde(default)]
    #[ts(optional)]
    pub due_date: Option<String>,
}

/// Changes to a release: only the fields present are changed. An empty
/// `due_date` clears it.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct ReleasePatch {
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub status: Option<ReleaseStatus>,
    #[serde(default)]
    #[ts(optional)]
    pub due_date: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub checklist: Option<Vec<ChecklistItem>>,
}

/// A release with the progress of its tickets.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReleaseWithStats {
    pub release: Release,
    /// Tickets in the release; cancelled ones are not counted.
    pub total: i64,
    pub done: i64,
    pub blocked: i64,
    #[ts(type = "number")]
    pub minutes_left: i64,
}

/// A ticket as shown in lists, boards and Today.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct TicketSummary {
    pub id: String,
    /// Display key such as `PG-45` (or the temporary key of an unsynced ticket).
    pub key: String,
    pub number: Option<i64>,
    pub project_id: String,
    pub project_key: String,
    pub project_name: String,
    pub project_color: String,
    pub project_status: ProjectStatus,
    pub title: String,
    pub status: TicketStatus,
    pub priority: Priority,
    #[serde(rename = "type")]
    pub ticket_type: TicketType,
    pub estimate_minutes: Option<i64>,
    pub due_date: Option<String>,
    pub epic_id: Option<String>,
    pub release_id: Option<String>,
    pub parked: bool,
    pub blocked: bool,
    pub position: f64,
    pub labels: Vec<Label>,
    pub created_at: i64,
    pub updated_at: i64,
    /// When the ticket was closed (Done or Cancelled).
    pub done_at: Option<i64>,
    /// Why a cancelled ticket was dropped, if the person said.
    pub cancel_reason: Option<String>,
    /// When the weekly close moved the ticket to History.
    pub archived_at: Option<i64>,
    /// The project's custom board column the ticket sits in, inside its
    /// status; None is the status's own column.
    pub board_column_id: Option<String>,
    /// That column's name.
    pub board_column: Option<String>,
}

/// A custom column on a project's board. It belongs to a stage (a board
/// status), so the WIP limit and History still see the stage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BoardColumn {
    pub id: String,
    pub stage: TicketStatus,
    pub name: String,
}

/// A project's board: the names it gave its stages' own columns, and its
/// custom columns in board order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct BoardSetup {
    /// Stage (todo, in_progress, review, done) to its name on this board,
    /// for stages that were renamed.
    pub stage_names: BTreeMap<String, String>,
    pub columns: Vec<BoardColumn>,
}

/// One column in the Board columns dialog. A new column has no id.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct BoardColumnInput {
    #[serde(default)]
    #[ts(optional)]
    pub id: Option<String>,
    pub stage: TicketStatus,
    pub name: String,
}

/// What the Board columns dialog saves: the whole setup, replacing the old one.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct SaveBoardSetup {
    #[serde(default)]
    pub stage_names: BTreeMap<String, String>,
    pub columns: Vec<BoardColumnInput>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TicketDetail {
    pub ticket: TicketSummary,
    /// TipTap document JSON, or null for an empty description.
    pub description_json: Option<String>,
    pub epic: Option<Epic>,
    pub comments: Vec<Comment>,
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct NewTicket {
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    #[ts(optional)]
    pub status: Option<TicketStatus>,
    #[serde(default)]
    #[ts(optional)]
    pub priority: Option<Priority>,
    #[serde(default, rename = "type")]
    #[ts(optional)]
    pub ticket_type: Option<TicketType>,
    #[serde(default)]
    #[ts(optional)]
    pub estimate_minutes: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub due_date: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub epic_id: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub label_ids: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub description_json: Option<String>,
    /// A custom board column of the project, inside `status`.
    #[serde(default)]
    #[ts(optional)]
    pub board_column_id: Option<String>,
}

/// A partial ticket update. A missing field is left alone; `null` clears a
/// nullable field. Status changes go through `move_ticket`.
#[derive(Debug, Clone, Default, TS)]
#[ts(export)]
pub struct TicketPatch {
    #[ts(optional)]
    pub title: Option<String>,
    #[ts(optional)]
    pub description_json: Option<Option<String>>,
    #[ts(optional)]
    pub priority: Option<Priority>,
    #[ts(optional, rename = "type")]
    pub ticket_type: Option<TicketType>,
    #[ts(optional)]
    pub estimate_minutes: Option<Option<i64>>,
    #[ts(optional)]
    pub due_date: Option<Option<String>>,
    #[ts(optional)]
    pub epic_id: Option<Option<String>>,
    #[ts(optional)]
    pub release_id: Option<Option<String>>,
    #[ts(optional)]
    pub parked: Option<bool>,
    #[ts(optional)]
    pub blocked: Option<bool>,
    /// Moves the ticket to another project. It gets a new key there; the old
    /// key is never reused.
    #[ts(optional)]
    pub project_id: Option<String>,
    /// Why a cancelled ticket was cancelled; `null` clears it. Only a
    /// cancelled ticket takes one.
    #[ts(optional)]
    pub cancel_reason: Option<Option<String>>,
}

/// Wire form of [`TicketPatch`], kept separate so the TypeScript generator
/// never sees the `deserialize_with` attributes.
#[derive(Deserialize)]
struct TicketPatchWire {
    #[serde(default)]
    title: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    description_json: Option<Option<String>>,
    #[serde(default)]
    priority: Option<Priority>,
    #[serde(default, rename = "type")]
    ticket_type: Option<TicketType>,
    #[serde(default, deserialize_with = "double_option")]
    estimate_minutes: Option<Option<i64>>,
    #[serde(default, deserialize_with = "double_option")]
    due_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    epic_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    release_id: Option<Option<String>>,
    #[serde(default)]
    parked: Option<bool>,
    #[serde(default)]
    blocked: Option<bool>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    cancel_reason: Option<Option<String>>,
}

impl<'de> Deserialize<'de> for TicketPatch {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = TicketPatchWire::deserialize(d)?;
        Ok(TicketPatch {
            title: w.title,
            description_json: w.description_json,
            priority: w.priority,
            ticket_type: w.ticket_type,
            estimate_minutes: w.estimate_minutes,
            due_date: w.due_date,
            epic_id: w.epic_id,
            release_id: w.release_id,
            parked: w.parked,
            blocked: w.blocked,
            project_id: w.project_id,
            cancel_reason: w.cancel_reason,
        })
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct MoveTicket {
    pub id: String,
    pub status: TicketStatus,
    /// Board position; omitted means the end of the column.
    #[serde(default)]
    #[ts(optional)]
    pub position: Option<f64>,
    /// Set after the person confirmed moving past the WIP limit.
    #[serde(default)]
    #[ts(optional)]
    pub confirm_over_wip: Option<bool>,
    /// With status `cancelled`: why the ticket was dropped.
    #[serde(default)]
    #[ts(optional)]
    pub reason: Option<String>,
    /// From the board: the custom column the ticket was dropped in, or an
    /// empty string for the status's own column. Left out, the column is
    /// kept when the status stays and cleared when it changes.
    #[serde(default)]
    #[ts(optional)]
    pub board_column_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct TicketFilter {
    #[serde(default)]
    #[ts(optional)]
    pub project_ids: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub statuses: Option<Vec<TicketStatus>>,
    #[serde(default)]
    #[ts(optional)]
    pub priorities: Option<Vec<Priority>>,
    #[serde(default)]
    #[ts(optional)]
    pub types: Option<Vec<TicketType>>,
    #[serde(default)]
    #[ts(optional)]
    pub label_ids: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub epic_ids: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub release_ids: Option<Vec<String>>,
    /// true: only tickets in History; false or missing: only those not in it.
    #[serde(default)]
    #[ts(optional)]
    pub archived: Option<bool>,
    /// true: only parked; false or missing: only not parked.
    #[serde(default)]
    #[ts(optional)]
    pub parked: Option<bool>,
    /// Only tickets in active projects (the all-projects board and Today).
    #[serde(default)]
    #[ts(optional)]
    pub active_projects_only: Option<bool>,
    /// Done tickets older than this (UTC ms) are left out.
    #[serde(default)]
    #[ts(optional)]
    pub done_since: Option<i64>,
    /// Matches key or title.
    #[serde(default)]
    #[ts(optional)]
    pub text: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub due: Option<DueFilter>,
    /// Only tickets due on or after this date (YYYY-MM-DD).
    #[serde(default)]
    #[ts(optional)]
    pub due_from: Option<String>,
    /// Only tickets due on or before this date (YYYY-MM-DD).
    #[serde(default)]
    #[ts(optional)]
    pub due_to: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Comment {
    pub id: String,
    pub ticket_id: String,
    pub body_json: String,
    /// "me", or the agent's name.
    pub author: String,
    pub is_agent: bool,
    pub created_at: i64,
    pub edited_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Attachment {
    pub id: String,
    pub ticket_id: String,
    pub sha256: String,
    pub filename: String,
    pub mime: String,
    pub size: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ActivityEntry {
    pub id: String,
    pub ts: i64,
    /// "me", "system" or "agent:<name>".
    pub actor: String,
    pub action: String,
    pub entity: String,
    pub entity_id: String,
    /// Human-readable summary, for example "moved PG-44 to In progress".
    pub summary: String,
    pub ticket_key: Option<String>,
    pub can_undo: bool,
    pub undone_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct NextAction {
    pub project: ProjectWithStats,
    /// The ticket to pick up next in this project, if any.
    pub ticket: Option<TicketSummary>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TodayView {
    /// Local date, YYYY-MM-DD.
    pub date: String,
    pub focus: Vec<TicketSummary>,
    pub focus_max: u32,
    pub planned_minutes: i64,
    pub capacity_minutes: i64,
    pub done_today: i64,
    pub in_progress: i64,
    pub wip_limit: u32,
    pub active_projects: i64,
    pub active_project_cap: u32,
    /// Overdue first, then due within 3 days.
    pub due: Vec<TicketSummary>,
    /// Open tickets in active projects past their due date.
    pub overdue_count: i64,
    /// Open tickets in active projects due from today to Sunday.
    pub due_week_count: i64,
    /// Ranked list to plan from (not already in focus).
    pub suggestions: Vec<TicketSummary>,
    pub next_actions: Vec<NextAction>,
    pub inbox: Vec<TicketSummary>,
    pub inbox_count: i64,
    pub agent_activity: Vec<ActivityEntry>,
}

/// Counts for the sidebar badges.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Counts {
    pub inbox: i64,
    pub parked: i64,
    pub in_progress: i64,
    pub active_projects: i64,
}

/// A sticky note: text or a checklist, shown in its own window on the
/// desktop. Notes are not tickets and have no keys.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub kind: NoteKind,
    pub body: String,
    pub items: Vec<ChecklistItem>,
    pub color: String,
    /// Above every window; otherwise at desktop level.
    pub pinned: bool,
    /// Shown on the desktop; otherwise only in the Notes panel.
    pub visible: bool,
    pub archived_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct NewNote {
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<NoteKind>,
    #[serde(default)]
    #[ts(optional)]
    pub title: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub color: Option<String>,
}

/// Changes to a note: only the fields present are changed. Switching
/// `kind` turns lines into checklist items or back.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct NotePatch {
    #[serde(default)]
    #[ts(optional)]
    pub title: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<NoteKind>,
    #[serde(default)]
    #[ts(optional)]
    pub body: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub items: Option<Vec<ChecklistItem>>,
    #[serde(default)]
    #[ts(optional)]
    pub color: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub pinned: Option<bool>,
    #[serde(default)]
    #[ts(optional)]
    pub visible: Option<bool>,
}

/// One change to one field of a ticket, for the History tab.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TicketEvent {
    pub id: String,
    pub ticket_id: String,
    pub at: i64,
    /// "user", "agent:<name>", "cli" or "system".
    pub actor: String,
    /// title, description, status, priority, type, epic, release, labels,
    /// due, estimate, parked, blocked, archived, project, cancel_reason,
    /// comment, comment_edit, comment_delete, attachment, today, created,
    /// imported or deleted.
    pub field: String,
    pub field_label: String,
    /// One change writes its events with one batch id.
    pub batch_id: String,
    /// Readable values; None reads as "none".
    pub old_text: Option<String>,
    pub new_text: Option<String>,
    /// Description events: the revisions to compare.
    pub old_revision: Option<String>,
    pub new_revision: Option<String>,
    /// Description and comment events: the full text before and after, as
    /// markdown, for the inline diff.
    pub old_body: Option<String>,
    pub new_body: Option<String>,
    /// Set on an undo: the event it reversed.
    pub undone_of: Option<String>,
    /// True once a later event reversed this one.
    pub undone: bool,
    /// True when Undo can reverse it now (latest change to its field).
    pub can_undo: bool,
    /// True when an edit made on another device at about the same time
    /// replaced this one during sync, so its value never showed. "Use this
    /// version" puts it back.
    pub lost: bool,
}

/// A release on the calendar: on its due date until it ships, then on the
/// day it shipped.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CalendarRelease {
    pub id: String,
    pub project_id: String,
    pub project_key: String,
    pub project_color: String,
    pub name: String,
    pub status: ReleaseStatus,
    /// Local date, YYYY-MM-DD.
    pub date: String,
    pub shipped: bool,
}

/// How one day's Today plan went: tasks planned, and how many of them were
/// done that same day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PlanDay {
    /// Local date, YYYY-MM-DD.
    pub date: String,
    pub planned: i64,
    pub done: i64,
}

/// Everything the Calendar shows for a range of days.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CalendarView {
    pub from: String,
    pub to: String,
    pub today: String,
    /// Open tasks due in the range.
    pub due: Vec<TicketSummary>,
    /// Tasks done in the range, shown on the day they were done.
    pub done: Vec<TicketSummary>,
    /// Open tasks due before today.
    pub overdue: Vec<TicketSummary>,
    /// Open tasks with no due date, most pressing first.
    pub no_date: Vec<TicketSummary>,
    pub no_date_count: i64,
    pub releases: Vec<CalendarRelease>,
    /// Days up to today in the range that had a plan.
    pub plan_days: Vec<PlanDay>,
    pub capacity_minutes: i64,
}

/// One week (Monday to Sunday) of a report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ReportWeek {
    /// The Monday, YYYY-MM-DD.
    pub start: String,
    pub created: i64,
    pub done: i64,
    /// Done tasks that had a due date, and how many were done by it.
    pub done_with_due: i64,
    pub done_on_time: i64,
    pub planned: i64,
    pub planned_done: i64,
    /// Open tasks at the end of the week (now, for this week).
    pub open_at_end: i64,
}

/// A slice of the done work: a project, a type or an epic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ReportShare {
    /// The project or epic id, or the type; empty for "No epic".
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub tasks: i64,
    pub minutes: i64,
}

/// Reports for the last few weeks, for all projects or one.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReportView {
    pub today: String,
    /// Oldest first; the last one is this week.
    pub weeks: Vec<ReportWeek>,
    /// The last 28 days that had a plan.
    pub plan_days: Vec<PlanDay>,
    pub by_project: Vec<ReportShare>,
    pub by_type: Vec<ReportShare>,
    pub by_epic: Vec<ReportShare>,
    /// Open tasks (not in the Inbox), parked ones included.
    pub open_count: i64,
    pub parked_count: i64,
    pub inbox_count: i64,
    /// Open tasks older than 90 days, and how many of those are parked.
    pub old_count: i64,
    pub old_parked: i64,
    /// The five oldest open tasks.
    pub oldest: Vec<TicketSummary>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_tells_missing_from_null_from_a_value() {
        let p: TicketPatch = serde_json::from_str(r#"{"title": "New"}"#).unwrap();
        assert_eq!(p.title.as_deref(), Some("New"));
        assert_eq!(p.due_date, None, "missing: leave as is");

        let p: TicketPatch = serde_json::from_str(r#"{"due_date": null}"#).unwrap();
        assert_eq!(p.due_date, Some(None), "null: clear it");

        let p: TicketPatch =
            serde_json::from_str(r#"{"due_date": "2026-12-31", "estimate_minutes": 30}"#).unwrap();
        assert_eq!(p.due_date, Some(Some("2026-12-31".into())));
        assert_eq!(p.estimate_minutes, Some(Some(30)));
    }

    #[test]
    fn priorities_sort_urgent_first_and_statuses_parse() {
        let mut all = Priority::ALL.to_vec();
        all.sort_by_key(|p| p.rank());
        assert_eq!(
            all,
            [
                Priority::Urgent,
                Priority::High,
                Priority::Medium,
                Priority::Low
            ]
        );
        for s in TicketStatus::ALL {
            assert_eq!(TicketStatus::parse(s.as_str()), Some(*s));
        }
        assert_eq!(TicketStatus::parse("finished"), None);
        assert!(TicketStatus::Done.is_closed() && TicketStatus::Cancelled.is_closed());
        assert!(!TicketStatus::Review.is_closed());
    }
}
