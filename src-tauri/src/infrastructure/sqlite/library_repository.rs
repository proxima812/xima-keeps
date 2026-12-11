//! Versions, backlinks, saved searches, the day's note and habit days.

use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::{params, OptionalExtension as _, Row};

use crate::domain::clock::Timestamp;
use crate::domain::ids::NoteId;
use crate::domain::library::{LibraryRepository, NoteVersion, SavedSearch};
use crate::domain::notes::{Note, NoteType};
use crate::error::{AppError, AppResult, DatabaseError};

use super::note_repository::{keep_version, map_note, NOTE_COLUMNS};
use super::Database;

pub struct SqliteLibraryRepository {
    database: Arc<Database>,
}

impl SqliteLibraryRepository {
    #[must_use]
    pub fn new(database: Arc<Database>) -> Self {
        Self { database }
    }
}

fn map_version(row: &Row<'_>) -> rusqlite::Result<NoteVersion> {
    let snapshot: String = row.get(2)?;
    // Written by `keep_version` only, so a row that does not parse is damage
    // rather than a format to support; it reads as an empty version.
    let parsed: serde_json::Value = serde_json::from_str(&snapshot).unwrap_or_default();
    let text = |key: &str| {
        parsed
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    Ok(NoteVersion {
        id: row.get(0)?,
        note_id: row.get(1)?,
        title: text("title").unwrap_or_default(),
        content_text: text("contentText").unwrap_or_default(),
        content_json: text("contentJson"),
        created_at: Timestamp::from_millis(row.get(3)?),
    })
}

/// `query_json` holds the search as an object so later fields — a tag, a
/// note type — can be added without a migration.
fn map_search(row: &Row<'_>) -> rusqlite::Result<SavedSearch> {
    let query: String = row.get(2)?;
    let parsed: serde_json::Value = serde_json::from_str(&query).unwrap_or_default();
    Ok(SavedSearch {
        id: row.get(0)?,
        name: row.get(1)?,
        text: parsed
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        created_at: Timestamp::from_millis(row.get(3)?),
    })
}

impl LibraryRepository for SqliteLibraryRepository {
    fn versions(&self, note_id: NoteId) -> AppResult<Vec<NoteVersion>> {
        self.database.with_connection(|connection| {
            let mut statement = connection
                .prepare(
                    "SELECT id, entity_id, snapshot_json, created_at FROM activity_history
                      WHERE entity_type = 'note' AND entity_id = ?1 AND action = 'snapshot'
                      ORDER BY created_at DESC",
                )
                .map_err(AppError::from)?;
            let rows = statement
                .query_map([note_id.to_string()], map_version)
                .map_err(AppError::from)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
        })
    }

    fn version(&self, id: &str) -> AppResult<Option<NoteVersion>> {
        self.database.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT id, entity_id, snapshot_json, created_at FROM activity_history
                      WHERE id = ?1 AND entity_type = 'note' AND action = 'snapshot'",
                    [id],
                    map_version,
                )
                .optional()
                .map_err(AppError::from)
        })
    }

    fn keep_version(&self, note: &Note, now: Timestamp) -> AppResult<()> {
        self.database
            .in_transaction(|transaction| keep_version(transaction, note, now, true))
    }

    fn backlinks(&self, note_id: NoteId) -> AppResult<Vec<Note>> {
        self.database.with_connection(|connection| {
            let columns = NOTE_COLUMNS
                .split(", ")
                .map(|column| format!("notes.{}", column.trim()))
                .collect::<Vec<_>>()
                .join(", ");
            let mut statement = connection
                .prepare(&format!(
                    "SELECT {columns} FROM note_links
                       JOIN notes ON notes.id = note_links.source_note_id
                      WHERE note_links.target_note_id = ?1 AND notes.deleted_at IS NULL
                      ORDER BY notes.updated_at DESC"
                ))
                .map_err(AppError::from)?;
            let rows = statement
                .query_map([note_id], map_note)
                .map_err(AppError::from)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
        })
    }

    fn saved_searches(&self) -> AppResult<Vec<SavedSearch>> {
        self.database.with_connection(|connection| {
            let mut statement = connection
                .prepare(
                    "SELECT id, name, query_json, created_at FROM saved_searches
                      ORDER BY position, created_at",
                )
                .map_err(AppError::from)?;
            let rows = statement
                .query_map([], map_search)
                .map_err(AppError::from)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
        })
    }

    fn save_search(&self, search: &SavedSearch) -> AppResult<()> {
        self.database.with_connection(|connection| {
            connection
                .execute(
                    "INSERT INTO saved_searches (id, name, query_json, is_smart_folder, position, created_at, updated_at)
                     VALUES (?1, ?2, ?3, 1, (SELECT COALESCE(MAX(position), 0) + 1 FROM saved_searches), ?4, ?4)",
                    params![
                        search.id,
                        search.name,
                        serde_json::json!({ "text": search.text }).to_string(),
                        search.created_at.as_millis(),
                    ],
                )
                .map(|_| ())
                .map_err(AppError::from)
        })
    }

    fn delete_saved_search(&self, id: &str) -> AppResult<()> {
        self.database.with_connection(|connection| {
            connection
                .execute("DELETE FROM saved_searches WHERE id = ?1", [id])
                .map(|_| ())
                .map_err(AppError::from)
        })
    }

    fn daily_note(&self, start: Timestamp, end: Timestamp) -> AppResult<Option<Note>> {
        self.database.with_connection(|connection| {
            connection
                .query_row(
                    &format!(
                        "SELECT {NOTE_COLUMNS} FROM notes
                          WHERE note_type = ?1 AND deleted_at IS NULL
                            AND created_at >= ?2 AND created_at < ?3
                          ORDER BY created_at LIMIT 1"
                    ),
                    params![
                        NoteType::DailyNote.as_str(),
                        start.as_millis(),
                        end.as_millis()
                    ],
                    map_note,
                )
                .optional()
                .map_err(AppError::from)
        })
    }

    fn habit_days(&self, notes: &[NoteId], from: &str) -> AppResult<HashMap<NoteId, Vec<String>>> {
        if notes.is_empty() {
            return Ok(HashMap::new());
        }
        self.database.with_connection(|connection| {
            // Placeholders from the slice length, never from user text.
            let placeholders = vec!["?"; notes.len()].join(", ");
            let mut statement = connection
                .prepare(&format!(
                    "SELECT note_id, day FROM habit_checks
                      WHERE day >= ? AND note_id IN ({placeholders})
                      ORDER BY day DESC"
                ))
                .map_err(AppError::from)?;
            let bound =
                std::iter::once(from.to_owned()).chain(notes.iter().map(ToString::to_string));
            let mut rows = statement
                .query(rusqlite::params_from_iter(bound))
                .map_err(AppError::from)?;
            let mut by_note: HashMap<NoteId, Vec<String>> = HashMap::new();
            while let Some(row) = rows.next().map_err(AppError::from)? {
                let note: NoteId = row.get(0).map_err(AppError::from)?;
                let day: String = row.get(1).map_err(AppError::from)?;
                by_note.entry(note).or_default().push(day);
            }
            Ok(by_note)
        })
    }

    fn toggle_habit_day(&self, note_id: NoteId, day: &str, now: Timestamp) -> AppResult<bool> {
        self.database.in_transaction(|transaction| {
            let removed = transaction
                .execute(
                    "DELETE FROM habit_checks WHERE note_id = ?1 AND day = ?2",
                    params![note_id, day],
                )
                .map_err(AppError::from)?;
            if removed > 0 {
                return Ok(false);
            }
            transaction
                .execute(
                    "INSERT INTO habit_checks (note_id, day, created_at) VALUES (?1, ?2, ?3)",
                    params![note_id, day, now.as_millis()],
                )
                .map_err(|error| match error {
                    rusqlite::Error::SqliteFailure(inner, _)
                        if inner.code == rusqlite::ErrorCode::ConstraintViolation =>
                    {
                        AppError::Database(DatabaseError::NotFound {
                            entity: "note",
                            id: note_id.to_string(),
                        })
                    }
                    other => AppError::from(other),
                })?;
            Ok(true)
        })
    }
}
