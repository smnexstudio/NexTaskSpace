//! Business rules shared by the UI commands and ntscli-task, so both
//! follow the same WIP, cap and validation rules.

pub mod activity;
pub mod board_columns;
pub mod calendar;
pub mod capture;
pub mod detail;
pub mod history;
pub mod labels;
pub mod notes;
pub mod overview;
pub mod profile;
pub mod projects;
pub mod query;
pub mod releases;
pub mod reports;
pub mod ticket_history;
pub mod ticket_write;
pub mod tickets;
pub mod today;
pub mod undo;

/// Today's local date as YYYY-MM-DD.
pub fn local_today() -> String {
    chrono::Local::now()
        .date_naive()
        .format("%Y-%m-%d")
        .to_string()
}

#[cfg(test)]
mod tests;
