//! The attachments table.

use std::sync::Arc;

use rusqlite::{params, OptionalExtension as _, Row};

use crate::domain::attachments::{Attachment, AttachmentRepository};
use crate::domain::clock::Timestamp;
use crate::domain::ids::{AttachmentId, NoteId};
use crate::error::{AppError, AppResult};

use super::Database;

const COLUMNS: &str = "id, note_id, relative_path, name, mime, size_bytes, sha256, \
                       thumbnail_path, created_at, updated_at";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: row.get("id")?,
        note_id: row.get("note_id")?,
        relative_path: row.get("relative_path")?,
        name: row.get("name")?,
        mime: row.get("mime")?,
        size_bytes: row.get("size_bytes")?,
        sha256: row.get("sha256")?,
        thumbnail_path: row.get("thumbnail_path")?,
        created_at: Timestamp::from_millis(row.get("created_at")?),
        updated_at: Timestamp::from_millis(row.get("updated_at")?),
    })
}

pub struct SqliteAttachmentRepository {
    database: Arc<Database>,
}

impl SqliteAttachmentRepository {
    #[must_use]
    pub fn new(database: Arc<Database>) -> Self {
        Self { database }
    }
}

impl AttachmentRepository for SqliteAttachmentRepository {
    fn insert(&self, attachment: &Attachment, extracted_text: &str) -> AppResult<()> {
        self.database.with_connection(|connection| {
            connection
                .execute(
                    "INSERT INTO attachments (
                         id, note_id, relative_path, name, mime, size_bytes, sha256,
                         thumbnail_path, created_at, updated_at, extracted_text
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        attachment.id,
                        attachment.note_id,
                        attachment.relative_path,
                        attachment.name,
                        attachment.mime,
                        attachment.size_bytes,
                        attachment.sha256,
                        attachment.thumbnail_path,
                        attachment.created_at.as_millis(),
                        attachment.updated_at.as_millis(),
                        extracted_text,
                    ],
                )
                .map(|_| ())
                .map_err(AppError::from)
        })
    }

    fn get(&self, id: AttachmentId) -> AppResult<Option<Attachment>> {
        self.database.with_connection(|connection| {
            connection
                .query_row(
                    &format!("SELECT {COLUMNS} FROM attachments WHERE id = ?1"),
                    [id],
                    from_row,
                )
                .optional()
                .map_err(AppError::from)
        })
    }

    fn list_for_note(&self, note_id: NoteId) -> AppResult<Vec<Attachment>> {
        self.database.with_connection(|connection| {
            let mut statement = connection
                .prepare_cached(&format!(
                    "SELECT {COLUMNS} FROM attachments
                      WHERE note_id = ?1 AND deleted_at IS NULL
                      ORDER BY created_at, id"
                ))
                .map_err(AppError::from)?;
            let rows = statement
                .query_map([note_id], from_row)
                .map_err(AppError::from)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
        })
    }

    fn delete(&self, id: AttachmentId) -> AppResult<()> {
        self.database.in_transaction(|transaction| {
            // A cover that no longer exists is not a cover; leaving the id on
            // the note would make every card ask for a file that is gone.
            transaction
                .execute(
                    "UPDATE notes SET background = NULL WHERE background = ?1",
                    [id.to_string()],
                )
                .map_err(AppError::from)?;
            transaction
                .execute("DELETE FROM attachments WHERE id = ?1", [id])
                .map(|_| ())
                .map_err(AppError::from)
        })
    }

    fn orphans(&self) -> AppResult<Vec<Attachment>> {
        self.database.with_connection(|connection| {
            let mut statement = connection
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM attachments WHERE note_id IS NULL"
                ))
                .map_err(AppError::from)?;
            let rows = statement.query_map([], from_row).map_err(AppError::from)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
        })
    }
}
