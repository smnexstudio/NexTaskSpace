//! Commands for projects, tickets, labels and epics.

use tauri::State;

use crate::db::now_ms;
use crate::error::AppResult;
use crate::models::*;
use crate::services::{
    self, activity, detail, history, labels, projects, query, releases, tickets, today,
};
use crate::state::AppState;

// ---- projects ----

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> AppResult<Vec<ProjectWithStats>> {
    let today = services::local_today();
    state
        .db
        .read(|c| projects::list_with_stats(c, &today, now_ms()))
}

#[tauri::command]
pub fn create_project(state: State<'_, AppState>, input: NewProject) -> AppResult<ProjectCreated> {
    state.db.write(&Actor::Me, |w| projects::create(w, input))
}

#[tauri::command]
pub fn update_project(
    state: State<'_, AppState>,
    id: String,
    patch: ProjectPatch,
) -> AppResult<Project> {
    state
        .db
        .write(&Actor::Me, |w| projects::update(w, &id, patch))
}

#[tauri::command]
pub fn set_project_status(
    state: State<'_, AppState>,
    id: String,
    status: ProjectStatus,
) -> AppResult<Project> {
    state
        .db
        .write(&Actor::Me, |w| projects::set_status(w, &id, status))
}

#[tauri::command]
pub fn delete_project(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.write(&Actor::Me, |w| projects::delete(w, &id))
}

// ---- tickets ----

#[tauri::command]
pub fn list_tickets(
    state: State<'_, AppState>,
    filter: TicketFilter,
) -> AppResult<Vec<TicketSummary>> {
    state.db.read(|c| query::list(c, &filter))
}

#[tauri::command]
pub fn get_ticket(state: State<'_, AppState>, id: String) -> AppResult<TicketDetail> {
    state.db.read(|c| detail::get_detail(c, &id))
}

#[tauri::command]
pub fn add_comment(
    state: State<'_, AppState>,
    ticket_id: String,
    body_json: String,
) -> AppResult<Comment> {
    state.db.write(&Actor::Me, |w| {
        detail::add_comment(w, &ticket_id, &body_json, "me")
    })
}

#[tauri::command]
pub fn edit_comment(
    state: State<'_, AppState>,
    id: String,
    body_json: String,
) -> AppResult<Comment> {
    state
        .db
        .write(&Actor::Me, |w| detail::edit_comment(w, &id, &body_json))
}

#[tauri::command]
pub fn delete_comment(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state
        .db
        .write(&Actor::Me, |w| detail::delete_comment(w, &id))
}

#[tauri::command]
pub fn search_tickets(
    state: State<'_, AppState>,
    text: String,
    limit: Option<u32>,
) -> AppResult<Vec<TicketSummary>> {
    state
        .db
        .read(|c| tickets::search(c, &text, limit.unwrap_or(20).min(100)))
}

#[tauri::command]
pub fn create_ticket(state: State<'_, AppState>, input: NewTicket) -> AppResult<TicketSummary> {
    state.db.write(&Actor::Me, |w| tickets::create(w, input))
}

#[tauri::command]
pub fn update_ticket(
    state: State<'_, AppState>,
    id: String,
    patch: TicketPatch,
) -> AppResult<TicketSummary> {
    state
        .db
        .write(&Actor::Me, |w| tickets::update(w, &id, patch))
}

#[tauri::command]
pub fn move_ticket(state: State<'_, AppState>, input: MoveTicket) -> AppResult<TicketSummary> {
    state
        .db
        .write(&Actor::Me, |w| tickets::move_ticket(w, input))
}

#[tauri::command]
pub fn delete_ticket(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.write(&Actor::Me, |w| tickets::delete(w, &id))
}

#[tauri::command]
pub fn counts(state: State<'_, AppState>) -> AppResult<Counts> {
    state.db.read(|c| {
        let one = |sql: &str| -> AppResult<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
        Ok(Counts {
            inbox: one(
                "SELECT COUNT(*) FROM tickets t JOIN projects p ON p.id = t.project_id
                 WHERE t.status = 'inbox' AND t.parked = 0 AND t.deleted_at IS NULL AND p.deleted_at IS NULL",
            )?,
            parked: one(
                "SELECT COUNT(*) FROM tickets t JOIN projects p ON p.id = t.project_id
                 WHERE t.parked = 1 AND t.deleted_at IS NULL AND p.deleted_at IS NULL",
            )?,
            in_progress: tickets::in_progress_count(c)?,
            active_projects: projects::active_count(c)?,
        })
    })
}

// ---- labels and epics ----

/// Labels of one project, or of every project when none is given.
#[tauri::command]
pub fn list_labels(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> AppResult<Vec<Label>> {
    state
        .db
        .read(|c| labels::list_labels(c, project_id.as_deref()))
}

#[tauri::command]
pub fn project_labels(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<crate::models::LabelWithCount>> {
    state
        .db
        .read(|c| labels::labels_with_counts(c, &project_id))
}

#[tauri::command]
pub fn create_label(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    color: String,
) -> AppResult<Label> {
    state.db.write(&Actor::Me, |w| {
        labels::create_label(w, &project_id, &name, &color)
    })
}

#[tauri::command]
pub fn update_label(
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    color: Option<String>,
) -> AppResult<Label> {
    state
        .db
        .write(&Actor::Me, |w| labels::update_label(w, &id, name, color))
}

#[tauri::command]
pub fn delete_label(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.write(&Actor::Me, |w| labels::delete_label(w, &id))
}

#[tauri::command]
pub fn set_ticket_labels(
    state: State<'_, AppState>,
    ticket_id: String,
    label_ids: Vec<String>,
) -> AppResult<TicketSummary> {
    state.db.write(&Actor::Me, |w| {
        labels::set_ticket_labels(w, &ticket_id, &label_ids)?;
        tickets::get(w.conn(), &ticket_id)
    })
}

#[tauri::command]
pub fn list_epics(state: State<'_, AppState>, project_id: String) -> AppResult<Vec<Epic>> {
    state.db.read(|c| labels::list_epics(c, &project_id))
}

#[tauri::command]
pub fn create_epic(
    state: State<'_, AppState>,
    project_id: String,
    title: String,
    color: String,
) -> AppResult<Epic> {
    state.db.write(&Actor::Me, |w| {
        labels::create_epic(w, &project_id, &title, &color)
    })
}

#[tauri::command]
pub fn update_epic(state: State<'_, AppState>, id: String, patch: EpicPatch) -> AppResult<Epic> {
    state
        .db
        .write(&Actor::Me, |w| labels::update_epic(w, &id, patch))
}

#[tauri::command]
pub fn list_epics_with_stats(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<EpicWithStats>> {
    state.db.read(|c| labels::epics_with_stats(c, &project_id))
}

#[tauri::command]
pub fn project_overview(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<ProjectOverview> {
    let today = services::local_today();
    state
        .db
        .read(|c| services::overview::project_overview(c, &project_id, &today))
}

#[tauri::command]
pub fn delete_epic(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.write(&Actor::Me, |w| labels::delete_epic(w, &id))
}

// ---- releases ----

#[tauri::command]
pub fn list_releases(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<ReleaseWithStats>> {
    state.db.read(|c| releases::list(c, &project_id))
}

#[tauri::command]
pub fn create_release(state: State<'_, AppState>, input: NewRelease) -> AppResult<Release> {
    state.db.write(&Actor::Me, |w| releases::create(w, input))
}

#[tauri::command]
pub fn update_release(
    state: State<'_, AppState>,
    id: String,
    patch: ReleasePatch,
) -> AppResult<Release> {
    state
        .db
        .write(&Actor::Me, |w| releases::update(w, &id, patch))
}

#[tauri::command]
pub fn delete_release(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.write(&Actor::Me, |w| releases::delete(w, &id))
}

// ---- history ----

#[tauri::command]
pub fn list_history(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> AppResult<Vec<TicketSummary>> {
    state.db.read(|c| history::list(c, project_id.as_deref()))
}

/// Moves every closed ticket to History now, instead of on Monday.
#[tauri::command]
pub fn close_week_now(state: State<'_, AppState>) -> AppResult<usize> {
    state.db.write(&Actor::Me, history::close_now)
}

/// Writes one week of History as Markdown to a file the person picked.
#[tauri::command]
pub fn export_history_week(
    state: State<'_, AppState>,
    week: String,
    path: String,
) -> AppResult<()> {
    let md = state.db.read(|c| history::week_markdown(c, &week))?;
    std::fs::write(path, md)?;
    Ok(())
}

#[tauri::command]
pub fn reopen_ticket(state: State<'_, AppState>, id: String) -> AppResult<TicketSummary> {
    state.db.write(&Actor::Me, |w| history::reopen(w, &id))
}

// ---- calendar and reports ----

#[tauri::command]
pub fn calendar(
    state: State<'_, AppState>,
    from: String,
    to: String,
    project_id: Option<String>,
) -> AppResult<CalendarView> {
    let today = services::local_today();
    state
        .db
        .read(|c| services::calendar::view(c, &from, &to, project_id.as_deref(), &today))
}

#[tauri::command]
pub fn report(
    state: State<'_, AppState>,
    weeks: u32,
    project_id: Option<String>,
) -> AppResult<ReportView> {
    let today = services::local_today();
    state
        .db
        .read(|c| services::reports::view(c, weeks, project_id.as_deref(), &today, now_ms()))
}

// ---- today and activity ----

#[tauri::command]
pub fn get_today(state: State<'_, AppState>) -> AppResult<TodayView> {
    let date = services::local_today();
    state.db.write(&Actor::System, |w| {
        history::weekly_close(w, &date)?;
        today::rollover(w, &date)
    })?;
    state.db.read(|c| today::view(c, &date, now_ms()))
}

#[tauri::command]
pub fn plan_add(state: State<'_, AppState>, ticket_id: String) -> AppResult<()> {
    let date = services::local_today();
    state
        .db
        .write(&Actor::Me, |w| today::plan_add(w, &date, &ticket_id))
}

#[tauri::command]
pub fn plan_remove(state: State<'_, AppState>, ticket_id: String) -> AppResult<()> {
    let date = services::local_today();
    state
        .db
        .write(&Actor::Me, |w| today::plan_remove(w, &date, &ticket_id))
}

#[tauri::command]
pub fn plan_reorder(state: State<'_, AppState>, ticket_ids: Vec<String>) -> AppResult<()> {
    let date = services::local_today();
    state
        .db
        .write(&Actor::Me, |w| today::plan_reorder(w, &date, &ticket_ids))
}

#[tauri::command]
pub fn ticket_history(
    state: State<'_, AppState>,
    ticket_id: String,
) -> AppResult<Vec<crate::models::TicketEvent>> {
    state
        .db
        .read(|c| services::ticket_history::list(c, &ticket_id))
}

/// Body of one description revision (TipTap JSON), for View changes.
#[tauri::command]
pub fn ticket_revision(state: State<'_, AppState>, id: String) -> AppResult<Option<String>> {
    state
        .db
        .read(|c| services::ticket_write::revision_body(c, &id))
}

#[tauri::command]
pub fn undo_ticket_event(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state
        .db
        .write(&Actor::Me, |w| services::ticket_write::undo_event(w, &id))
}

/// "Use this version": puts back the value an edit lost during sync.
#[tauri::command]
pub fn restore_ticket_event(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.write(&Actor::Me, |w| {
        services::ticket_write::restore_event(w, &id)
    })
}

#[tauri::command]
pub fn recent_activity(
    state: State<'_, AppState>,
    limit: Option<u32>,
    agents_only: Option<bool>,
) -> AppResult<Vec<ActivityEntry>> {
    state.db.read(|c| {
        activity::recent(
            c,
            limit.unwrap_or(50).min(500),
            agents_only.unwrap_or(false),
        )
    })
}

// ---- unsaved edits ----

/// The main window says whether it holds unsaved edits.
#[tauri::command]
pub fn set_unsaved(unsaved: tauri::State<'_, crate::desktop::Unsaved>, value: bool) {
    unsaved.0.store(value, std::sync::atomic::Ordering::SeqCst);
}

/// Quits after the person answered "Save changes?".
#[tauri::command]
pub fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

// ---- quick capture ----

#[tauri::command]
pub fn capture_ticket(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    text: String,
    project_id: Option<String>,
) -> AppResult<TicketSummary> {
    let t = state.db.write(&Actor::Me, |w| {
        services::capture::capture(w, &text, project_id.as_deref())
    })?;
    crate::desktop::notify_changed(&app);
    Ok(t)
}

#[tauri::command]
pub fn open_capture(app: tauri::AppHandle) {
    crate::desktop::open_capture(&app);
}

#[tauri::command]
pub fn close_capture(app: tauri::AppHandle) {
    crate::desktop::hide_capture(&app);
}

// ---- board columns ----

#[tauri::command]
pub fn list_board_columns(state: State<'_, AppState>, project_id: String) -> AppResult<BoardSetup> {
    state
        .db
        .read(|c| services::board_columns::get(c, &project_id))
}

#[tauri::command]
pub fn save_board_columns(
    state: State<'_, AppState>,
    project_id: String,
    input: SaveBoardSetup,
) -> AppResult<BoardSetup> {
    state.db.write(&Actor::Me, |w| {
        services::board_columns::save(w, &project_id, input)
    })
}

// ---- profile picture ----

#[tauri::command]
pub fn get_profile_picture(state: State<'_, AppState>) -> AppResult<Option<String>> {
    state.db.read(services::profile::get)
}

#[tauri::command]
pub fn set_profile_picture(
    state: State<'_, AppState>,
    data_url: Option<String>,
) -> AppResult<Option<String>> {
    state.db.write(&Actor::Me, |w| {
        services::profile::set(w.conn(), data_url.as_deref(), w.now())?;
        services::profile::get(w.conn())
    })
}
