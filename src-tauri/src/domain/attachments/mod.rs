//! Files and photos kept with a note.
//!
//! The bytes live on disk under the app's private directory; the table holds
//! only where they are and what they are. A path is always relative to the
//! attachments root, because the sandbox path moves between installs.

use crate::domain::clock::Timestamp;
use crate::domain::ids::{AttachmentId, NoteId};
use crate::error::AppResult;

/// The biggest file a note will take. A phone photo is a few megabytes; this
/// leaves room for a PDF or a short recording without letting one file eat the
/// device.
pub const MAX_ATTACHMENT_BYTES: u64 = 25 * 1024 * 1024;

/// A thumbnail is drawn by the WebView at card size, so anything bigger than
/// this is not a thumbnail.
pub const MAX_THUMBNAIL_BYTES: u64 = 512 * 1024;

/// How long a stored name may be, in characters.
pub const MAX_NAME_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: AttachmentId,
    pub note_id: Option<NoteId>,
    pub relative_path: String,
    pub name: String,
    pub mime: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub thumbnail_path: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Attachment {
    #[must_use]
    pub fn is_image(&self) -> bool {
        self.mime.starts_with("image/")
    }
}

pub trait AttachmentRepository: Send + Sync {
    /// `extracted_text` is what search reaches inside the file by.
    ///
    /// # Errors
    /// Fails when the row cannot be written, including when the note is gone.
    fn insert(&self, attachment: &Attachment, extracted_text: &str) -> AppResult<()>;

    /// # Errors
    /// Fails when the query fails.
    fn get(&self, id: AttachmentId) -> AppResult<Option<Attachment>>;

    /// Oldest first, which is the order they were added in.
    ///
    /// # Errors
    /// Fails when the query fails.
    fn list_for_note(&self, note_id: NoteId) -> AppResult<Vec<Attachment>>;

    /// Removes the row and lets go of any note using it as its cover.
    ///
    /// # Errors
    /// Fails when the statement fails.
    fn delete(&self, id: AttachmentId) -> AppResult<()>;

    /// Rows whose note has been erased for good.
    ///
    /// # Errors
    /// Fails when the query fails.
    fn orphans(&self) -> AppResult<Vec<Attachment>>;
}

/// A name safe to show and to hand to the system picker.
///
/// Whatever the WebView reports is taken as a display name only: directory
/// parts are dropped and control characters removed, so nothing a file is
/// called can reach a path.
#[must_use]
pub fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "file".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// The extension the stored file gets: from the name when it has a plain one,
/// otherwise nothing. Only ASCII letters and digits survive, so it is safe as a
/// path component.
#[must_use]
pub fn stored_extension(name: &str) -> Option<String> {
    let (_, extension) = name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    let plain = !extension.is_empty()
        && extension.len() <= 8
        && extension
            .chars()
            .all(|character| character.is_ascii_alphanumeric());
    plain.then_some(extension)
}

/// A MIME type the core is willing to store: `type/subtype`, short, ASCII.
/// Anything else becomes the generic binary type rather than an error.
#[must_use]
pub fn clean_mime(mime: &str) -> String {
    let mime = mime.trim().to_ascii_lowercase();
    let valid = mime.len() <= 100
        && mime.split_once('/').is_some_and(|(kind, subtype)| {
            !kind.is_empty()
                && !subtype.is_empty()
                && mime.chars().all(|character| {
                    character.is_ascii_alphanumeric() || "/.+-_".contains(character)
                })
        });
    if valid {
        mime
    } else {
        "application/octet-stream".to_owned()
    }
}

/// How much of a text file search indexes. A note's attachments are found by
/// what they are about, which the first pages say.
pub const MAX_EXTRACTED_BYTES: usize = 200 * 1024;

/// The words search can find inside a file, when it is a kind of file whose
/// bytes are words. Anything else is found by its name alone.
#[must_use]
pub fn extract_text(mime: &str, bytes: &[u8]) -> String {
    let textual = mime.starts_with("text/")
        || matches!(
            mime,
            "application/json" | "application/xml" | "application/x-yaml" | "application/csv"
        );
    if !textual {
        return String::new();
    }
    let head = &bytes[..bytes.len().min(MAX_EXTRACTED_BYTES)];
    String::from_utf8_lossy(head).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_text_files_give_words_to_search() {
        assert_eq!(extract_text("text/plain", "молоко".as_bytes()), "молоко");
        assert_eq!(extract_text("image/png", b"\x89PNG"), "");
    }

    #[test]
    fn a_name_cannot_carry_a_path() {
        assert_eq!(clean_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_name("C:\\photos\\cat.jpg"), "cat.jpg");
        assert_eq!(clean_name(".."), "file");
        assert_eq!(clean_name("  "), "file");
    }

    #[test]
    fn only_plain_extensions_are_kept() {
        assert_eq!(stored_extension("Photo.JPG").as_deref(), Some("jpg"));
        assert_eq!(stored_extension("archive.tar.gz").as_deref(), Some("gz"));
        assert_eq!(stored_extension("noextension"), None);
        assert_eq!(stored_extension("weird.p/ng"), None);
    }

    #[test]
    fn an_odd_mime_becomes_binary() {
        assert_eq!(clean_mime("image/jpeg"), "image/jpeg");
        assert_eq!(clean_mime("Image/PNG"), "image/png");
        assert_eq!(clean_mime("nonsense"), "application/octet-stream");
        assert_eq!(
            clean_mime("text/html;charset=x"),
            "application/octet-stream"
        );
    }
}
