//! Adding, reading and letting go of the files kept with a note.
//!
//! The bytes arrive from the WebView already read: the system picker behind
//! `<input type="file">` hands the page a `File`, and the page is also where a
//! photo is shrunk to a card-sized thumbnail, because a canvas is there and an
//! image decoder in the core would be a megabyte of binary for one picture.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use sha2::{Digest as _, Sha256};

use crate::domain::attachments::{
    clean_mime, clean_name, extract_text, stored_extension, Attachment, AttachmentRepository,
    MAX_ATTACHMENT_BYTES, MAX_THUMBNAIL_BYTES,
};
use crate::domain::clock::SharedClock;
use crate::domain::ids::{AttachmentId, NoteId};
use crate::error::{AppError, AppResult, FileSystemError, ValidationError};
use crate::platform::DocumentStore;

/// What the WebView sends to attach one file.
pub struct NewAttachment {
    pub note_id: String,
    pub name: String,
    pub mime: String,
    /// The file itself, base64.
    pub data: String,
    /// A small JPEG for the card, base64. Only photos have one.
    pub thumbnail: Option<String>,
}

pub struct AttachmentUseCases {
    repository: Arc<dyn AttachmentRepository>,
    documents: Arc<dyn DocumentStore>,
    clock: SharedClock,
    root: PathBuf,
}

fn decode(data: &str, max: u64, field: &'static str) -> AppResult<Vec<u8>> {
    // Base64 is four characters per three bytes, so the length alone rules out
    // an oversized file before anything is decoded.
    let ceiling = usize::try_from(max / 3 * 4 + 4).unwrap_or(usize::MAX);
    if data.len() > ceiling {
        return Err(AppError::FileSystem(FileSystemError::TooLarge { max }));
    }
    STANDARD
        .decode(data)
        .map_err(|_| AppError::Validation(ValidationError::Invalid { field }))
}

impl AttachmentUseCases {
    #[must_use]
    pub fn new(
        repository: Arc<dyn AttachmentRepository>,
        documents: Arc<dyn DocumentStore>,
        clock: SharedClock,
        root: PathBuf,
    ) -> Self {
        Self {
            repository,
            documents,
            clock,
            root,
        }
    }

    fn path_of(&self, relative: &str) -> AppResult<PathBuf> {
        // Every stored path is one plain component written by `add`. Anything
        // else came from somewhere it should not have.
        let plain = Path::new(relative)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
        if !plain || relative.contains(['/', '\\']) {
            return Err(AppError::FileSystem(FileSystemError::PathEscape));
        }
        Ok(self.root.join(relative))
    }

    /// Stores the file and its thumbnail and records them against the note.
    ///
    /// # Errors
    /// Fails when the file is too large or not valid base64, when the note does
    /// not exist, or when the disk refuses the write.
    pub fn add(&self, request: NewAttachment) -> AppResult<Attachment> {
        let note_id = NoteId::parse(&request.note_id)?;
        let bytes = decode(&request.data, MAX_ATTACHMENT_BYTES, "data")?;
        if bytes.is_empty() {
            return Err(AppError::Validation(ValidationError::Required {
                field: "data",
            }));
        }
        let thumbnail = request
            .thumbnail
            .as_deref()
            .map(|data| decode(data, MAX_THUMBNAIL_BYTES, "thumbnail"))
            .transpose()?;

        let id = AttachmentId::new();
        let name = clean_name(&request.name);
        let mime = clean_mime(&request.mime);
        let relative_path = stored_extension(&name)
            .map_or_else(|| id.to_string(), |extension| format!("{id}.{extension}"));
        let thumbnail_path = thumbnail.as_ref().map(|_| format!("{id}.thumb.jpg"));

        fs::create_dir_all(&self.root)?;
        let file = self.path_of(&relative_path)?;
        fs::write(&file, &bytes)?;
        let thumb_file = match (&thumbnail_path, &thumbnail) {
            (Some(path), Some(data)) => {
                let path = self.path_of(path)?;
                if let Err(error) = fs::write(&path, data) {
                    let _ = fs::remove_file(&file);
                    return Err(error.into());
                }
                Some(path)
            }
            _ => None,
        };

        let now = self.clock.now();
        let attachment = Attachment {
            id,
            note_id: Some(note_id),
            relative_path,
            name,
            mime,
            size_bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            thumbnail_path,
            created_at: now,
            updated_at: now,
        };

        // A row that could not be written leaves no file behind it.
        let words = extract_text(&attachment.mime, &bytes);
        if let Err(error) = self.repository.insert(&attachment, &words) {
            let _ = fs::remove_file(&file);
            if let Some(path) = thumb_file {
                let _ = fs::remove_file(path);
            }
            return Err(error);
        }
        Ok(attachment)
    }

    /// # Errors
    /// Fails when the id is malformed or the query fails.
    pub fn list_for_note(&self, note_id: &str) -> AppResult<Vec<Attachment>> {
        self.repository.list_for_note(NoteId::parse(note_id)?)
    }

    fn existing(&self, id: &str) -> AppResult<Attachment> {
        let id = AttachmentId::parse(id)?;
        self.repository
            .get(id)?
            .ok_or_else(|| AppError::FileSystem(FileSystemError::NotFound))
    }

    /// The file, or its thumbnail, as a `data:` URL the WebView can show as is.
    ///
    /// Asking for the thumbnail of something that has none answers with the
    /// file itself, so a caller never has to know which photos were shrunk.
    ///
    /// # Errors
    /// Fails when the attachment or its file is gone.
    pub fn read(&self, id: &str, thumbnail: bool) -> AppResult<String> {
        let attachment = self.existing(id)?;
        let (relative, mime) = match (&attachment.thumbnail_path, thumbnail) {
            (Some(path), true) => (path.as_str(), "image/jpeg"),
            _ => (attachment.relative_path.as_str(), attachment.mime.as_str()),
        };
        let bytes = fs::read(self.path_of(relative)?)?;
        Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
    }

    /// Hands a copy to the system «save to» picker, which is how a file gets
    /// out of the app's private directory and into anything that can open it.
    ///
    /// # Errors
    /// Fails when the attachment is gone or the picker fails.
    pub fn export(&self, id: &str) -> AppResult<bool> {
        let attachment = self.existing(id)?;
        let path = self.path_of(&attachment.relative_path)?;
        let outcome =
            self.documents
                .export(&path.to_string_lossy(), &attachment.name, &attachment.mime)?;
        Ok(outcome.completed)
    }

    fn remove_files(&self, attachment: &Attachment) {
        for relative in
            std::iter::once(&attachment.relative_path).chain(attachment.thumbnail_path.as_ref())
        {
            if let Ok(path) = self.path_of(relative) {
                // A file already gone is the state this was trying to reach.
                if let Err(error) = fs::remove_file(path) {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        tracing::warn!(%error, "an attachment file could not be removed");
                    }
                }
            }
        }
    }

    /// # Errors
    /// Fails when the id is malformed or the row cannot be removed.
    pub fn delete(&self, id: &str) -> AppResult<()> {
        let attachment = self.existing(id)?;
        self.repository.delete(attachment.id)?;
        self.remove_files(&attachment);
        Ok(())
    }

    /// Lets go of every file whose note has been erased for good.
    ///
    /// The row survives the note (`ON DELETE SET NULL`), so this is what makes
    /// emptying the trash actually give the space back.
    ///
    /// # Errors
    /// Fails when the orphans cannot be listed or removed.
    pub fn sweep_orphans(&self) -> AppResult<u32> {
        let orphans = self.repository.orphans()?;
        for attachment in &orphans {
            self.repository.delete(attachment.id)?;
            self.remove_files(attachment);
        }
        Ok(u32::try_from(orphans.len()).unwrap_or(u32::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::{FixedClock, Timestamp};
    use crate::domain::notes::{NoteDraft, NoteRepository as _};
    use crate::infrastructure::sqlite::{
        Database, SqliteAttachmentRepository, SqliteNoteRepository,
    };
    use crate::platform::PickedDocument;

    struct NoDocuments;

    impl DocumentStore for NoDocuments {
        fn export(&self, _: &str, _: &str, _: &str) -> AppResult<PickedDocument> {
            Ok(PickedDocument::default())
        }

        fn import(&self, _: &str, _: &str) -> AppResult<PickedDocument> {
            Ok(PickedDocument::default())
        }
    }

    fn setup() -> (tempfile::TempDir, AttachmentUseCases, SqliteNoteRepository) {
        let directory = tempfile::tempdir().expect("temp dir");
        let clock: SharedClock = Arc::new(FixedClock::new(Timestamp::from_millis(1_000)));
        let database = Arc::new(Database::open_in_memory(1_000).expect("database"));
        let notes = SqliteNoteRepository::new(Arc::clone(&database), Arc::clone(&clock));
        let use_cases = AttachmentUseCases::new(
            Arc::new(SqliteAttachmentRepository::new(database)),
            Arc::new(NoDocuments),
            clock,
            directory.path().join("attachments"),
        );
        (directory, use_cases, notes)
    }

    #[test]
    fn a_file_round_trips_and_leaves_with_its_note() {
        let (_directory, attachments, notes) = setup();
        let note = notes.create(NoteDraft::default()).expect("note");

        let stored = attachments
            .add(NewAttachment {
                note_id: note.id.to_string(),
                name: "../cat.PNG".to_owned(),
                mime: "image/png".to_owned(),
                data: STANDARD.encode(b"png-bytes"),
                thumbnail: Some(STANDARD.encode(b"jpeg-bytes")),
            })
            .expect("adds");
        assert_eq!(stored.name, "cat.PNG");
        assert!(stored.relative_path.ends_with(".png"));

        let listed = attachments
            .list_for_note(&note.id.to_string())
            .expect("lists");
        assert_eq!(listed.len(), 1);

        let full = attachments
            .read(&stored.id.to_string(), false)
            .expect("reads");
        assert_eq!(
            full,
            format!("data:image/png;base64,{}", STANDARD.encode(b"png-bytes"))
        );
        let thumb = attachments
            .read(&stored.id.to_string(), true)
            .expect("reads");
        assert!(thumb.starts_with("data:image/jpeg;base64,"));

        notes.purge(note.id).expect("purges");
        assert_eq!(attachments.sweep_orphans().expect("sweeps"), 1);
        assert!(attachments.read(&stored.id.to_string(), false).is_err());
    }

    #[test]
    fn a_backup_carries_the_files_and_a_restore_puts_them_back() {
        use crate::domain::backup::BackupArchive as _;
        use crate::infrastructure::sqlite::SqliteBackupArchive;

        let directory = tempfile::tempdir().expect("temp dir");
        let root = directory.path().join("attachments");
        let clock: SharedClock = Arc::new(FixedClock::new(Timestamp::from_millis(1_000)));
        let database =
            Arc::new(Database::open(&directory.path().join("db.sqlite"), 1_000).expect("database"));
        let notes = SqliteNoteRepository::new(Arc::clone(&database), Arc::clone(&clock));
        let attachments = AttachmentUseCases::new(
            Arc::new(SqliteAttachmentRepository::new(Arc::clone(&database))),
            Arc::new(NoDocuments),
            Arc::clone(&clock),
            root.clone(),
        );
        let archive =
            SqliteBackupArchive::new(Arc::clone(&database), clock).with_attachments(root.clone());

        let note = notes.create(NoteDraft::default()).expect("note");
        let stored = attachments
            .add(NewAttachment {
                note_id: note.id.to_string(),
                name: "list.txt".to_owned(),
                mime: "text/plain".to_owned(),
                data: STANDARD.encode("молоко"),
                thumbnail: None,
            })
            .expect("adds");

        let backup = directory.path().join("backup.sqlite");
        archive.snapshot_to(&backup).expect("backs up");

        // Lost after the backup: the file on disk and a newer one added since.
        std::fs::remove_file(root.join(&stored.relative_path)).expect("removes");
        let later = attachments
            .add(NewAttachment {
                note_id: note.id.to_string(),
                name: "later.txt".to_owned(),
                mime: "text/plain".to_owned(),
                data: STANDARD.encode("позже"),
                thumbnail: None,
            })
            .expect("adds");

        archive.restore_from(&backup).expect("restores");

        assert_eq!(
            attachments
                .read(&stored.id.to_string(), false)
                .expect("is back"),
            format!("data:text/plain;base64,{}", STANDARD.encode("молоко"))
        );
        assert!(
            !root.join(&later.relative_path).exists(),
            "a file the restored notes do not know is let go"
        );
    }

    #[test]
    fn an_oversized_file_is_refused_before_decoding() {
        let (_directory, attachments, notes) = setup();
        let note = notes.create(NoteDraft::default()).expect("note");
        let huge = "A".repeat(usize::try_from(MAX_ATTACHMENT_BYTES).expect("fits") * 2);

        let error = attachments
            .add(NewAttachment {
                note_id: note.id.to_string(),
                name: "big.bin".to_owned(),
                mime: "application/octet-stream".to_owned(),
                data: huge,
                thumbnail: None,
            })
            .expect_err("too large");
        assert_eq!(error.code(), "file_too_large");
    }
}
