//! Wire types.
//!
//! Domain structs never cross the bridge directly: a DTO is a deliberate,
//! stable contract that can stay put while the domain model moves underneath.
//! Field names are camelCase to match the TypeScript side without a translation
//! layer on the frontend.

use serde::{Deserialize, Serialize};

use crate::domain::clock::Timestamp;
use crate::domain::notes::{
    Note, NoteDraft, NoteFilter, NotePatch, NoteScope, NoteSort, NoteType, Page, PageRequest,
};
use crate::domain::quick_notes::{settings as quick_notes_settings, QuickNoteSettings};
use crate::domain::search::{SearchEntity, SearchHit, SearchQuery};
use crate::error::{AppError, AppErrorDto};

use super::quick_notes::QuickNoteOutcome;
use super::use_cases::{ReminderSoundCatalog, ReminderView, SoundKind};
use crate::platform::SoundOption;

/// Uniform envelope for every command.
///
/// A failure is an ordinary value here rather than a rejected promise carrying
/// a stringified Rust error, which is what lets the frontend handle domain
/// failures and bridge failures differently.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult<T> {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<AppErrorDto>,
}

impl<T> CommandResult<T> {
    #[must_use]
    pub fn ok(data: T) -> Self {
        Self {
            success: true,
            data: Some(data),
            error: None,
        }
    }

    #[must_use]
    pub fn failed(error: &AppError) -> Self {
        // The full error, including any driver detail, stays in the log; only
        // the sanitised DTO travels to the UI.
        tracing::warn!(code = error.code(), "command failed");
        Self {
            success: false,
            data: None,
            error: Some(error.to_dto()),
        }
    }
}

impl<T> From<Result<T, AppError>> for CommandResult<T> {
    fn from(result: Result<T, AppError>) -> Self {
        match result {
            Ok(value) => Self::ok(value),
            Err(error) => Self::failed(&error),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageDto<T> {
    pub items: Vec<T>,
    pub total: u32,
    pub limit: u32,
    pub offset: u32,
    pub has_more: bool,
}

impl<T> PageDto<T> {
    /// `FnMut` rather than `Fn`: a page that hands each row something looked up
    /// once for the whole page — its tags, its reminders — takes them out of
    /// that lookup as it goes rather than copying them.
    pub fn from_page<S, F>(page: Page<S>, convert: F) -> Self
    where
        F: FnMut(S) -> T,
    {
        let has_more = page.has_more();
        Self {
            items: page.items.into_iter().map(convert).collect(),
            total: page.total,
            limit: page.limit,
            offset: page.offset,
            has_more,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteDto {
    pub id: String,
    pub note_type: NoteType,
    pub title: String,
    pub content_text: String,
    pub content_json: Option<String>,
    pub color: Option<String>,
    pub background: Option<String>,
    pub is_pinned: bool,
    pub is_favorite: bool,
    pub is_archived: bool,
    pub is_readonly: bool,
    pub is_locked: bool,
    pub position: i64,
    pub word_count: i64,
    pub char_count: i64,
    pub revision: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

impl From<Note> for NoteDto {
    fn from(note: Note) -> Self {
        Self {
            id: note.id.to_string(),
            note_type: note.note_type,
            title: note.title,
            content_text: note.content_text,
            content_json: note.content_json,
            color: note.color,
            background: note.background,
            is_pinned: note.is_pinned,
            is_favorite: note.is_favorite,
            is_archived: note.is_archived,
            is_readonly: note.is_readonly,
            is_locked: note.is_locked,
            position: note.position,
            word_count: note.word_count,
            char_count: note.char_count,
            revision: note.revision,
            created_at: note.created_at.as_millis(),
            updated_at: note.updated_at.as_millis(),
            deleted_at: note
                .deleted_at
                .map(crate::domain::clock::Timestamp::as_millis),
        }
    }
}

/// Summary shape for list rows. Sending the full body for every row would push
/// megabytes through JSON to render a list that shows two lines per note.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSummaryDto {
    pub id: String,
    pub note_type: NoteType,
    pub title: String,
    pub preview: String,
    pub color: Option<String>,
    /// The attachment shown as the card's cover, like a page's og:image.
    pub background: Option<String>,
    pub is_pinned: bool,
    pub is_favorite: bool,
    pub is_archived: bool,
    pub is_locked: bool,
    pub word_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    /// Names only, for the line of chips under the card. The list never needs
    /// their ids: tapping a chip is not a thing a card does.
    pub tags: Vec<String>,
}

impl NoteSummaryDto {
    /// Hangs the note's tags on a summary that was built without them.
    #[must_use]
    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        self.tags = tags;
        self
    }
}

/// How much body text a list row gets. Enough for two lines on a Pixel 8a.
const PREVIEW_CHARS: usize = 160;

impl From<Note> for NoteSummaryDto {
    fn from(note: Note) -> Self {
        // A locked note's card says only that it exists: the words and the
        // picture are what the lock is for, so they never leave the core.
        let preview: String = if note.is_locked {
            String::new()
        } else {
            note.content_text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<&str>>()
                .join(" ")
                .chars()
                .take(PREVIEW_CHARS)
                .collect()
        };

        Self {
            id: note.id.to_string(),
            note_type: note.note_type,
            title: note.title,
            preview,
            color: note.color,
            background: if note.is_locked {
                None
            } else {
                note.background
            },
            is_pinned: note.is_pinned,
            is_favorite: note.is_favorite,
            is_archived: note.is_archived,
            is_locked: note.is_locked,
            word_count: note.word_count,
            created_at: note.created_at.as_millis(),
            updated_at: note.updated_at.as_millis(),
            deleted_at: note
                .deleted_at
                .map(crate::domain::clock::Timestamp::as_millis),
            // Filled in by whoever has the whole page in hand: asking per note
            // would be one query a row.
            tags: Vec::new(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHitDto {
    pub entity: SearchEntity,
    pub id: String,
    pub title: String,
    pub snippet: String,
    pub rank: f64,
}

impl From<SearchHit> for SearchHitDto {
    fn from(hit: SearchHit) -> Self {
        Self {
            entity: hit.entity,
            id: hit.id,
            title: hit.title,
            snippet: hit.snippet,
            rank: hit.rank,
        }
    }
}

// ------------------------------------------------------------- requests --

/// Deserialises `Option<Option<T>>` so that an absent key and an explicit
/// `null` stay distinguishable.
///
/// Serde collapses both to `None` by default, which would make it impossible to
/// tell "do not touch the colour" from "remove the colour".
///
/// # Errors
/// Propagates the inner deserialiser's error.
fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateNoteRequest {
    pub note_type: Option<NoteType>,
    pub title: Option<String>,
    pub content_text: Option<String>,
    pub content_json: Option<String>,
    pub color: Option<String>,
    pub background: Option<String>,
}

impl From<CreateNoteRequest> for NoteDraft {
    fn from(request: CreateNoteRequest) -> Self {
        Self {
            note_type: request.note_type,
            title: request.title,
            content_text: request.content_text,
            content_json: request.content_json,
            color: request.color,
            background: request.background,
        }
    }
}

/// Partial update.
///
/// `Option<Option<T>>` distinguishes "not mentioned" from "set to null", which
/// is what lets the editor autosave the body without wiping the note colour.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNoteRequest {
    pub note_type: Option<NoteType>,
    pub title: Option<String>,
    pub content_text: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub content_json: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub color: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub background: Option<Option<String>>,
    pub is_pinned: Option<bool>,
    pub is_favorite: Option<bool>,
    pub is_archived: Option<bool>,
    pub is_readonly: Option<bool>,
    pub is_locked: Option<bool>,
    pub position: Option<i64>,
}

impl From<UpdateNoteRequest> for NotePatch {
    fn from(request: UpdateNoteRequest) -> Self {
        Self {
            note_type: request.note_type,
            title: request.title,
            content_text: request.content_text,
            content_json: request.content_json,
            color: request.color,
            background: request.background,
            is_pinned: request.is_pinned,
            is_favorite: request.is_favorite,
            is_archived: request.is_archived,
            is_readonly: request.is_readonly,
            is_locked: request.is_locked,
            position: request.position,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListNotesRequest {
    #[serde(default)]
    pub scope: NoteScope,
    #[serde(default)]
    pub sort: NoteSort,
    pub tag_id: Option<String>,
    pub note_type: Option<NoteType>,
    #[serde(default)]
    pub pinned_only: bool,
    #[serde(default)]
    pub untagged: bool,
    /// Only notes with a reminder still to come. The instant it is measured
    /// against is the core's own clock, not one the caller may send.
    #[serde(default)]
    pub has_reminder: bool,
    pub updated_after: Option<i64>,
    pub updated_before: Option<i64>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl ListNotesRequest {
    /// Converts to a domain filter, parsing any identifiers.
    ///
    /// `now` is what "a reminder still to come" is measured against; it is
    /// passed in rather than read here so that the list and the reminders shown
    /// on it answer as of the same instant.
    ///
    /// # Errors
    /// Fails when an identifier is not a UUID.
    pub fn to_filter(&self, now: crate::domain::clock::Timestamp) -> Result<NoteFilter, AppError> {
        Ok(NoteFilter {
            scope: self.scope,
            tag_id: self
                .tag_id
                .as_deref()
                .map(crate::domain::ids::TagId::parse)
                .transpose()?,
            note_type: self.note_type,
            pinned_only: self.pinned_only,
            untagged: self.untagged,
            has_reminder_after: self.has_reminder.then_some(now),
            updated_after: self
                .updated_after
                .map(crate::domain::clock::Timestamp::from_millis),
            updated_before: self
                .updated_before
                .map(crate::domain::clock::Timestamp::from_millis),
        })
    }

    #[must_use]
    pub fn to_page(&self) -> PageRequest {
        PageRequest::new(self.limit.unwrap_or(50), self.offset.unwrap_or(0))
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub text: String,
    #[serde(default)]
    pub entities: Vec<SearchEntity>,
    pub tag_id: Option<String>,
    pub note_type: Option<NoteType>,
    pub created_after: Option<i64>,
    pub created_before: Option<i64>,
    #[serde(default)]
    pub has_reminder: bool,
    #[serde(default)]
    pub has_attachment: bool,
    #[serde(default)]
    pub include_archived: bool,
    #[serde(default)]
    pub include_trashed: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl SearchRequest {
    /// Converts to a domain query, parsing any identifiers.
    ///
    /// # Errors
    /// Fails when an identifier is not a UUID.
    pub fn to_query(&self) -> Result<SearchQuery, AppError> {
        Ok(SearchQuery {
            text: self.text.clone(),
            entities: self.entities.clone(),
            tag_id: self
                .tag_id
                .as_deref()
                .map(crate::domain::ids::TagId::parse)
                .transpose()?,
            note_type: self.note_type,
            created_after: self
                .created_after
                .map(crate::domain::clock::Timestamp::from_millis),
            created_before: self
                .created_before
                .map(crate::domain::clock::Timestamp::from_millis),
            has_reminder: self.has_reminder,
            has_attachment: self.has_attachment,
            include_archived: self.include_archived,
            include_trashed: self.include_trashed,
        })
    }

    #[must_use]
    pub fn to_page(&self) -> PageRequest {
        PageRequest::new(self.limit.unwrap_or(30), self.offset.unwrap_or(0))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertReminderRequest {
    /// The reminder being edited, or absent to add another one to the note.
    #[serde(default)]
    pub reminder_id: Option<String>,
    pub note_id: String,
    pub title: String,
    pub body: String,
    pub scheduled_at: i64,
    pub timezone: String,
    pub sound: String,
    /// RFC 5545 rule, or absent for a reminder that happens once.
    #[serde(default)]
    pub recurrence: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderDto {
    pub id: String,
    pub note_id: String,
    pub occurrence_id: String,
    pub title: String,
    pub body: String,
    pub scheduled_at: i64,
    pub timezone: String,
    pub sound: String,
    pub effective_sound_id: String,
    pub effective_sound_label: String,
    pub is_exact: bool,
    /// RFC 5545 rule, or absent when the reminder happens once.
    pub recurrence: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderSoundDto {
    pub id: String,
    pub label: String,
    /// `"preset"`, `"system"` or `"custom"` — part of the wire contract.
    pub kind: &'static str,
}

const fn kind_name(kind: SoundKind) -> &'static str {
    match kind {
        SoundKind::Preset => "preset",
        SoundKind::System => "system",
        SoundKind::Custom => "custom",
    }
}

impl ReminderSoundDto {
    /// A freshly imported file is by definition a custom sound.
    #[must_use]
    pub fn custom(sound: SoundOption) -> Self {
        Self {
            id: sound.id,
            label: sound.label,
            kind: kind_name(SoundKind::Custom),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIconDto {
    pub id: String,
    pub label: String,
    pub accent: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIconCatalogDto {
    pub selected_id: String,
    pub items: Vec<AppIconDto>,
}

impl From<crate::application::app_icons::AppIconCatalog> for AppIconCatalogDto {
    fn from(catalog: crate::application::app_icons::AppIconCatalog) -> Self {
        Self {
            selected_id: catalog.selected_id,
            items: catalog
                .items
                .into_iter()
                .map(|icon| AppIconDto {
                    id: icon.id.to_owned(),
                    label: icon.label.to_owned(),
                    accent: icon.accent.to_owned(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDto {
    pub id: String,
    pub title: String,
    pub completed: bool,
    pub position: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProgressDto {
    pub total: i64,
    pub completed: i64,
}

impl From<crate::domain::tasks::Task> for TaskDto {
    fn from(task: crate::domain::tasks::Task) -> Self {
        Self {
            id: task.id.to_string(),
            title: task.title,
            completed: task.status.is_completed(),
            position: task.position,
        }
    }
}

impl From<crate::domain::tasks::TaskProgress> for TaskProgressDto {
    fn from(progress: crate::domain::tasks::TaskProgress) -> Self {
        Self {
            total: progress.total,
            completed: progress.completed,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagDto {
    pub id: String,
    pub name: String,
    pub usage_count: i64,
    pub color: Option<String>,
}

impl From<crate::domain::organisation::Tag> for TagDto {
    fn from(tag: crate::domain::organisation::Tag) -> Self {
        Self {
            id: tag.id.to_string(),
            name: tag.name,
            usage_count: tag.usage_count,
            color: tag.color,
        }
    }
}

/// What a pasted address turned out to be, as the editor shows it.
///
/// `title` and `icon` are both nullable and both often null: a page the phone
/// could not reach still comes back as a preview, so the editor can tell «not
/// read yet» from «read, and there was nothing».
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkPreviewDto {
    pub url: String,
    pub title: Option<String>,
    /// A `data:` URL, ready to go straight into `background-image`.
    pub icon: Option<String>,
    /// False when the last attempt did not reach the site. What is shown may
    /// still be worth showing — it is simply older than it looks.
    pub ok: bool,
}

impl From<crate::domain::links::LinkPreview> for LinkPreviewDto {
    fn from(preview: crate::domain::links::LinkPreview) -> Self {
        Self {
            url: preview.url,
            title: preview.title,
            icon: preview.icon,
            ok: preview.ok,
        }
    }
}

/// What a backup or restore did, as the settings screen reports it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupOutcomeDto {
    /// False when the user backed out of the picker, which the screen shows as
    /// nothing having happened rather than as a failure.
    pub completed: bool,
    pub file_name: Option<String>,
    pub note_count: i64,
    pub reminder_count: i64,
    pub size_bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecordDto {
    pub file_name: String,
    pub size_bytes: u64,
    pub note_count: i64,
    pub created_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderSoundCatalogDto {
    pub default_sound_id: String,
    pub items: Vec<ReminderSoundDto>,
}

impl From<ReminderView> for ReminderDto {
    fn from(view: ReminderView) -> Self {
        let scheduled = view.scheduled;
        Self {
            id: scheduled.reminder.id.to_string(),
            note_id: scheduled.reminder.note_id.to_string(),
            occurrence_id: scheduled.occurrence.id.to_string(),
            title: scheduled.reminder.title,
            body: scheduled.reminder.body,
            scheduled_at: scheduled.reminder.scheduled_at.as_millis(),
            timezone: scheduled.reminder.timezone,
            sound: scheduled.reminder.sound,
            effective_sound_id: view.effective_sound.id,
            effective_sound_label: view.effective_sound.label,
            is_exact: scheduled.occurrence.is_exact,
            recurrence: scheduled
                .reminder
                .recurrence
                .map(|rule| rule.rule().to_owned()),
        }
    }
}

impl From<crate::application::backup::BackupOutcome> for BackupOutcomeDto {
    fn from(outcome: crate::application::backup::BackupOutcome) -> Self {
        Self {
            completed: outcome.completed,
            file_name: outcome.file_name,
            note_count: outcome.note_count,
            reminder_count: outcome.reminder_count,
            size_bytes: outcome.size_bytes,
        }
    }
}

impl From<crate::domain::backup::BackupRecord> for BackupRecordDto {
    fn from(record: crate::domain::backup::BackupRecord) -> Self {
        Self {
            file_name: record.file_name,
            size_bytes: record.size_bytes,
            note_count: record.note_count,
            created_at: record.created_at.as_millis(),
        }
    }
}

impl From<ReminderSoundCatalog> for ReminderSoundCatalogDto {
    fn from(catalog: ReminderSoundCatalog) -> Self {
        Self {
            default_sound_id: catalog.default_sound_id,
            items: catalog
                .items
                .into_iter()
                .map(|sound| ReminderSoundDto {
                    id: sound.id,
                    label: sound.label,
                    kind: kind_name(sound.kind),
                })
                .collect(),
        }
    }
}

/// What a dictated phrase turned into.
///
/// The reminder is optional and its failure travels beside it rather than in
/// place of the whole answer: "the note was made, the alarm was not, and here
/// is why" is one outcome the screen has to be able to draw.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteDto {
    pub note: NoteDto,
    pub reminder: Option<ReminderDto>,
    pub reminder_error: Option<AppErrorDto>,
    /// The instant the phrase named, before the lead was taken off it.
    pub spoken_at: Option<i64>,
    /// Minutes actually taken off that instant.
    pub lead_minutes: u16,
    /// What the recogniser heard, so the screen can show it back.
    pub transcript: String,
}

impl From<QuickNoteOutcome> for QuickNoteDto {
    fn from(outcome: QuickNoteOutcome) -> Self {
        Self {
            note: NoteDto::from(outcome.note),
            reminder: outcome.reminder.map(ReminderDto::from),
            reminder_error: outcome.reminder_error.as_ref().map(AppError::to_dto),
            spoken_at: outcome.spoken_at.map(Timestamp::as_millis),
            lead_minutes: outcome.lead_minutes,
            transcript: outcome.transcript,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickNoteSettingsDto {
    /// Minutes between the reminder and the time the phrase named.
    pub lead_minutes: u16,
    /// `HH:MM` used when the phrase named no time.
    pub fallback_time: String,
    /// The leads the picker offers, in minutes.
    ///
    /// Sent rather than written into the screen, the way the reminder time
    /// presets are: which amounts are worth offering is a product decision, and
    /// product decisions live in the core. A stored lead that is not on the
    /// list is added to it, so the current setting is always visible.
    pub offered_leads: Vec<u16>,
    /// Days ahead of today the fallback time lands on: 0 today, 1 tomorrow.
    pub fallback_day_offset: u16,
    /// The furthest day the core will accept, so the field can say no first.
    pub max_fallback_day_offset: u16,
}

impl From<QuickNoteSettings> for QuickNoteSettingsDto {
    fn from(settings: QuickNoteSettings) -> Self {
        Self {
            lead_minutes: settings.lead_minutes(),
            fallback_time: settings.fallback_time().label(),
            offered_leads: quick_notes_settings::offered_leads(settings.lead_minutes()),
            fallback_day_offset: settings.fallback_day_offset(),
            max_fallback_day_offset: quick_notes_settings::MAX_FALLBACK_DAY_OFFSET,
        }
    }
}

/// The "later" amount, with the amounts the picker offers.
///
/// The list comes from the core the way the dictation leads do: which amounts
/// are worth offering is a product decision, and a stored amount that is not
/// among them is added so the setting is always visible.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnoozeSettingDto {
    pub minutes: i64,
    pub offered: Vec<i64>,
}

/// A note and everything still due on it, for the reminders screen.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteWithRemindersDto {
    pub note: NoteSummaryDto,
    /// Soonest first. Never empty: a note with none is not on that screen.
    pub reminders: Vec<ReminderDto>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_successful_result_carries_data_and_no_error() {
        let json = serde_json::to_value(CommandResult::ok(42_i32)).expect("serialises");
        assert_eq!(json["success"], serde_json::json!(true));
        assert_eq!(json["data"], serde_json::json!(42));
        assert!(json.get("error").is_none());
    }

    #[test]
    fn a_failed_result_carries_the_dto_and_no_data() {
        let error = AppError::Notification(crate::error::NotificationError::ExactAlarmDenied);
        let json = serde_json::to_value(CommandResult::<i32>::failed(&error)).expect("serialises");
        assert_eq!(json["success"], serde_json::json!(false));
        assert!(json.get("data").is_none());
        assert_eq!(
            json["error"]["code"],
            serde_json::json!("exact_alarm_permission_denied")
        );
        assert_eq!(json["error"]["kind"], serde_json::json!("notification"));
    }

    #[test]
    fn a_list_preview_collapses_blank_lines() {
        let note = Note {
            id: crate::domain::ids::NoteId::new(),
            note_type: NoteType::Text,
            title: "Заметка".to_owned(),
            content_text: "первая\n\n\n   вторая  ".to_owned(),
            content_json: None,
            color: None,
            background: None,
            is_pinned: false,
            is_favorite: false,
            is_archived: false,
            is_readonly: false,
            is_locked: false,
            position: 0,
            word_count: 2,
            char_count: 20,
            revision: 1,
            created_at: crate::domain::clock::Timestamp::from_millis(0),
            updated_at: crate::domain::clock::Timestamp::from_millis(0),
            deleted_at: None,
        };
        let summary = NoteSummaryDto::from(note);
        assert_eq!(summary.preview, "первая вторая");
    }

    #[test]
    fn a_list_preview_is_bounded() {
        let note = Note {
            id: crate::domain::ids::NoteId::new(),
            note_type: NoteType::Text,
            title: String::new(),
            content_text: "я".repeat(1000),
            content_json: None,
            color: None,
            background: None,
            is_pinned: false,
            is_favorite: false,
            is_archived: false,
            is_readonly: false,
            is_locked: false,
            position: 0,
            word_count: 1,
            char_count: 1000,
            revision: 1,
            created_at: crate::domain::clock::Timestamp::from_millis(0),
            updated_at: crate::domain::clock::Timestamp::from_millis(0),
            deleted_at: None,
        };
        let summary = NoteSummaryDto::from(note);
        assert_eq!(
            summary.preview.chars().count(),
            PREVIEW_CHARS,
            "a huge note must not be shipped whole to render one row"
        );
    }

    #[test]
    fn a_list_request_defaults_to_the_active_scope() {
        let request: ListNotesRequest = serde_json::from_str("{}").expect("deserialises");
        assert_eq!(request.scope, NoteScope::Active);
        assert_eq!(request.to_page().limit, 50);
    }

    #[test]
    fn a_bad_identifier_in_a_request_is_rejected() {
        let request = ListNotesRequest {
            tag_id: Some("not-a-uuid".to_owned()),
            ..ListNotesRequest::default()
        };
        let error = request
            .to_filter(Timestamp::from_millis(0))
            .expect_err("must not reach SQL");
        assert_eq!(error.code(), "validation_invalid");
    }

    #[test]
    fn an_update_distinguishes_absent_from_null() {
        let absent: UpdateNoteRequest =
            serde_json::from_str(r#"{"title":"x"}"#).expect("deserialises");
        assert_eq!(absent.color, None, "an unmentioned field is left alone");

        let cleared: UpdateNoteRequest =
            serde_json::from_str(r#"{"color":null}"#).expect("deserialises");
        assert_eq!(
            cleared.color,
            Some(None),
            "an explicit null clears the field"
        );

        let set: UpdateNoteRequest =
            serde_json::from_str(r#"{"color":"red"}"#).expect("deserialises");
        assert_eq!(set.color, Some(Some("red".to_owned())));
    }

    #[test]
    fn a_reminder_dto_exposes_the_effective_sound_and_accuracy() {
        let json = serde_json::to_value(ReminderDto {
            id: "reminder".to_owned(),
            note_id: "note".to_owned(),
            occurrence_id: "occurrence".to_owned(),
            title: "Проверить".to_owned(),
            body: String::new(),
            scheduled_at: 1_800_000_000_000,
            timezone: "Asia/Almaty".to_owned(),
            sound: "default".to_owned(),
            effective_sound_id: "death_and_rebirth".to_owned(),
            effective_sound_label: "Death & Rebirth".to_owned(),
            is_exact: false,
            recurrence: None,
        })
        .expect("serialises");

        assert_eq!(json["effectiveSoundId"], "death_and_rebirth");
        assert_eq!(json["effectiveSoundLabel"], "Death & Rebirth");
        assert_eq!(json["isExact"], false);
    }

    #[test]
    fn a_reminder_view_converts_to_the_wire_contract() {
        use crate::application::use_cases::{EffectiveSound, ReminderView};
        use crate::domain::clock::Timestamp;
        use crate::domain::ids::{NoteId, ReminderId, ReminderOccurrenceId};
        use crate::domain::reminders::{Reminder, ReminderOccurrence, ScheduledReminder};

        let note_id = NoteId::new();
        let reminder_id = ReminderId::new();
        let occurrence_id = ReminderOccurrenceId::new();
        let dto = ReminderDto::from(ReminderView {
            scheduled: ScheduledReminder {
                reminder: Reminder {
                    id: reminder_id,
                    note_id,
                    title: "Проверить".into(),
                    body: "Текст".into(),
                    scheduled_at: Timestamp::from_millis(2_000),
                    timezone: "Asia/Almaty".into(),
                    sound: "default".into(),
                    recurrence: None,
                    is_enabled: true,
                },
                occurrence: ReminderOccurrence {
                    id: occurrence_id,
                    reminder_id,
                    occurrence_at: Timestamp::from_millis(2_000),
                    alarm_request_code: 7,
                    is_exact: true,
                },
            },
            effective_sound: EffectiveSound {
                id: "death_and_rebirth".to_owned(),
                label: "Death & Rebirth".to_owned(),
                alarm_sound_id: "death_and_rebirth".to_owned(),
            },
        });

        assert_eq!(dto.note_id, note_id.to_string());
        assert_eq!(dto.occurrence_id, occurrence_id.to_string());
        assert_eq!(dto.effective_sound_id, "death_and_rebirth");
    }

    #[test]
    fn a_sound_catalog_converts_to_the_wire_contract() {
        use crate::application::use_cases::{CatalogSound, ReminderSoundCatalog};

        let dto = ReminderSoundCatalogDto::from(ReminderSoundCatalog {
            default_sound_id: "death_and_rebirth".into(),
            items: vec![
                CatalogSound {
                    id: "death_and_rebirth".into(),
                    label: "Death & Rebirth".into(),
                    kind: SoundKind::Preset,
                },
                CatalogSound {
                    id: "system:content://media/1".into(),
                    label: "Chime".into(),
                    kind: SoundKind::System,
                },
                CatalogSound {
                    id: "custom:beep.ogg".into(),
                    label: "beep".into(),
                    kind: SoundKind::Custom,
                },
            ],
        });

        assert_eq!(dto.default_sound_id, "death_and_rebirth");
        let json = serde_json::to_value(&dto).expect("serialises");
        assert_eq!(json["items"][0]["kind"], "preset");
        assert_eq!(json["items"][1]["kind"], "system");
        assert_eq!(json["items"][2]["kind"], "custom");
        assert_eq!(json["items"][2]["id"], "custom:beep.ogg");
    }

    #[test]
    fn a_picked_custom_sound_converts_with_the_custom_kind() {
        let json = serde_json::to_value(ReminderSoundDto::custom(SoundOption {
            id: "custom:beep.ogg".into(),
            label: "beep".into(),
        }))
        .expect("serialises");

        assert_eq!(json["id"], "custom:beep.ogg");
        assert_eq!(json["label"], "beep");
        assert_eq!(json["kind"], "custom");
    }
}

// --------------------------------------------------------- attachments --

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentDto {
    pub id: String,
    pub note_id: Option<String>,
    pub name: String,
    pub mime: String,
    pub size_bytes: i64,
    /// Whether a card-sized copy exists, so a list of photos need not read
    /// the originals.
    pub has_thumbnail: bool,
    pub created_at: i64,
}

impl From<crate::domain::attachments::Attachment> for AttachmentDto {
    fn from(attachment: crate::domain::attachments::Attachment) -> Self {
        Self {
            id: attachment.id.to_string(),
            note_id: attachment.note_id.map(|id| id.to_string()),
            name: attachment.name,
            mime: attachment.mime,
            size_bytes: attachment.size_bytes,
            has_thumbnail: attachment.thumbnail_path.is_some(),
            created_at: attachment.created_at.as_millis(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddAttachmentRequest {
    pub note_id: String,
    pub name: String,
    pub mime: String,
    /// Base64 of the file.
    pub data: String,
    /// Base64 of a small JPEG, for photos.
    pub thumbnail: Option<String>,
}

impl From<AddAttachmentRequest> for crate::application::attachments::NewAttachment {
    fn from(request: AddAttachmentRequest) -> Self {
        Self {
            note_id: request.note_id,
            name: request.name,
            mime: request.mime,
            data: request.data,
            thumbnail: request.thumbnail,
        }
    }
}

// ------------------------------------------------------------- library --

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteVersionDto {
    pub id: String,
    pub title: String,
    pub content_text: String,
    pub created_at: i64,
}

impl From<crate::domain::library::NoteVersion> for NoteVersionDto {
    fn from(version: crate::domain::library::NoteVersion) -> Self {
        Self {
            id: version.id,
            title: version.title,
            content_text: version.content_text,
            created_at: version.created_at.as_millis(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSearchDto {
    pub id: String,
    pub name: String,
    pub text: String,
}

impl From<crate::domain::library::SavedSearch> for SavedSearchDto {
    fn from(search: crate::domain::library::SavedSearch) -> Self {
        Self {
            id: search.id,
            name: search.name,
            text: search.text,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HabitProgressDto {
    pub streak: u32,
    pub done_today: bool,
    pub days: Vec<String>,
}

impl From<crate::domain::library::HabitProgress> for HabitProgressDto {
    fn from(progress: crate::domain::library::HabitProgress) -> Self {
        Self {
            streak: progress.streak,
            done_today: progress.done_today,
            days: progress.days,
        }
    }
}
