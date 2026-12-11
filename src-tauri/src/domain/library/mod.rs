//! What the library knows about notes beyond the notes themselves: the
//! versions they went through, which ones point at which, the searches worth
//! keeping, the note for each day, and the days a habit was kept.

use std::collections::HashMap;

use chrono::{Days, NaiveDate};

use crate::domain::clock::Timestamp;
use crate::domain::ids::NoteId;
use crate::domain::notes::Note;
use crate::error::{AppError, AppResult, ValidationError};

/// What a note said at one moment, kept so it can be put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteVersion {
    pub id: String,
    pub note_id: NoteId,
    pub title: String,
    pub content_text: String,
    pub content_json: Option<String>,
    pub created_at: Timestamp,
}

/// A search someone asked to keep, shown as a chip to run again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedSearch {
    pub id: String,
    pub name: String,
    pub text: String,
    pub created_at: Timestamp,
}

/// How a habit is going, as its card and its tracker show it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HabitProgress {
    /// Days in a row up to today, or up to yesterday while today is still open.
    pub streak: u32,
    pub done_today: bool,
    /// The kept days inside the window asked about, newest first.
    pub days: Vec<String>,
}

/// How many days of a habit the tracker shows.
pub const HABIT_WINDOW_DAYS: u64 = 35;

/// The longest name a saved search may have, in characters.
pub const MAX_SAVED_SEARCH_NAME: usize = 60;

pub trait LibraryRepository: Send + Sync {
    /// Newest first.
    ///
    /// # Errors
    /// Fails when the query fails.
    fn versions(&self, note_id: NoteId) -> AppResult<Vec<NoteVersion>>;

    /// # Errors
    /// Fails when the query fails.
    fn version(&self, id: &str) -> AppResult<Option<NoteVersion>>;

    /// Keeps the note as it is now, however recently the last version was kept.
    ///
    /// # Errors
    /// Fails when the write fails.
    fn keep_version(&self, note: &Note, now: Timestamp) -> AppResult<()>;

    /// Notes that link to this one, not in the trash, most recently changed
    /// first.
    ///
    /// # Errors
    /// Fails when the query fails.
    fn backlinks(&self, note_id: NoteId) -> AppResult<Vec<Note>>;

    /// # Errors
    /// Fails when the query fails.
    fn saved_searches(&self) -> AppResult<Vec<SavedSearch>>;

    /// # Errors
    /// Fails when the write fails.
    fn save_search(&self, search: &SavedSearch) -> AppResult<()>;

    /// # Errors
    /// Fails when the write fails.
    fn delete_saved_search(&self, id: &str) -> AppResult<()>;

    /// The day's note: the first `daily_note` made inside `[start, end)`.
    ///
    /// # Errors
    /// Fails when the query fails.
    fn daily_note(&self, start: Timestamp, end: Timestamp) -> AppResult<Option<Note>>;

    /// Kept days on or after `from`, newest first, for each of the notes.
    ///
    /// # Errors
    /// Fails when the query fails.
    fn habit_days(&self, notes: &[NoteId], from: &str) -> AppResult<HashMap<NoteId, Vec<String>>>;

    /// Marks the day kept, or unmarks it. Answers whether it is kept now.
    ///
    /// # Errors
    /// Fails when the note does not exist or the write fails.
    fn toggle_habit_day(&self, note_id: NoteId, day: &str, now: Timestamp) -> AppResult<bool>;
}

/// Parses a calendar day the app sends, `YYYY-MM-DD`.
///
/// # Errors
/// Returns [`ValidationError::Invalid`] for anything else.
pub fn parse_day(day: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map_err(|_| AppError::Validation(ValidationError::Invalid { field: "day" }))
}

/// The first day of the tracker's window that ends on `today`.
#[must_use]
pub fn window_start(today: NaiveDate) -> NaiveDate {
    today
        .checked_sub_days(Days::new(HABIT_WINDOW_DAYS - 1))
        .unwrap_or(today)
}

/// Days in a row the habit was kept, counted back from today.
///
/// A day not yet kept today does not break the run — the day is not over — so
/// the count then starts from yesterday instead.
#[must_use]
pub fn progress(days: Vec<String>, today: NaiveDate) -> HabitProgress {
    let kept: std::collections::HashSet<NaiveDate> =
        days.iter().filter_map(|day| parse_day(day).ok()).collect();
    let done_today = kept.contains(&today);

    let mut cursor = if done_today {
        Some(today)
    } else {
        today.checked_sub_days(Days::new(1))
    };
    let mut streak = 0_u32;
    while let Some(day) = cursor.filter(|day| kept.contains(day)) {
        streak += 1;
        cursor = day.checked_sub_days(Days::new(1));
    }

    HabitProgress {
        streak,
        done_today,
        days,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        parse_day(text).expect("a day")
    }

    #[test]
    fn a_streak_counts_back_from_today() {
        let days = vec!["2026-11-26", "2026-11-25", "2026-11-24", "2026-11-20"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let progress = progress(days, day("2026-11-26"));
        assert_eq!(progress.streak, 3);
        assert!(progress.done_today);
    }

    #[test]
    fn today_still_open_does_not_break_the_run() {
        let days = vec!["2026-11-25".to_owned(), "2026-11-24".to_owned()];
        let progress = progress(days, day("2026-11-26"));
        assert_eq!(progress.streak, 2);
        assert!(!progress.done_today);
    }

    #[test]
    fn a_missed_day_ends_the_run() {
        let days = vec!["2026-11-24".to_owned()];
        assert_eq!(progress(days, day("2026-11-26")).streak, 0);
    }

    #[test]
    fn a_malformed_day_is_refused() {
        assert!(parse_day("26.11.2026").is_err());
        assert!(parse_day("2026-02-30").is_err());
    }
}
