//! Settings › Agents: the skill agents use with ntscli-task, and undoing their
//! changes. Whether agents may change anything is the `agents_can_change`
//! setting, which ntscli-task checks.

use tauri::State;

use crate::error::AppResult;
use crate::models::{Actor, AgentSetup};
use crate::services::undo;
use crate::state::AppState;

#[tauri::command]
pub fn undo_activity(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.write(&Actor::Me, |w| undo::undo(w, &id))
}

/// The agents Settings can set up, each with its command and skill text.
#[tauri::command]
pub fn agent_setups() -> Vec<AgentSetup> {
    crate::skill::setups()
}
