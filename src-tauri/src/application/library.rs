//! Versions, backlinks, saved searches, the day's note and habits.

use std::collections::HashMap;
use std::sync::Arc;

use crate::application::use_cases::NoteUseCases;
use crate::domain::clock::{SharedClock, Timestamp};
use crate::domain::ids::NoteId;
use crate::domain::library::{
    parse_day, progress, window_start, HabitProgress, LibraryRepository, NoteVersion, SavedSearch,
    MAX_SAVED_SEARCH_NAME,
};
use crate::domain::notes::{Note, NoteDraft, NotePatch, NoteType};
use crate::error::{AppError, AppResult, DatabaseError, ValidationError};

pub struct LibraryUseCases {
    repository: Arc<dyn LibraryRepository>,
    notes: Arc<NoteUseCases>,
    clock: SharedClock,
}

impl LibraryUseCases {
    #[must_use]
    pub fn new(
        repository: Arc<dyn LibraryRepository>,
        notes: Arc<NoteUseCases>,
        clock: SharedClock,
    ) -> Self {
        Self {
            repository,
            notes,
            clock,
        }
    }

    fn note(&self, id: &str) -> AppResult<Note> {
        self.notes.get(id)?.ok_or_else(|| {
            AppError::Database(DatabaseError::NotFound {
                entity: "note",
                id: id.to_owned(),
            })
        })
    }

    /// # Errors
    /// Fails when the id is malformed or the query fails.
    pub fn versions(&self, note_id: &str) -> AppResult<Vec<NoteVersion>> {
        self.repository.versions(NoteId::parse(note_id)?)
    }

    /// Puts a version back. What the note says now is kept first, so going back
    /// is itself something that can be undone.
    ///
    /// # Errors
    /// Fails when the version does not belong to the note or the write fails.
    pub fn restore_version(&self, note_id: &str, version_id: &str) -> AppResult<Note> {
        let note = self.note(note_id)?;
        let version = self
            .repository
            .version(version_id)?
            .filter(|version| version.note_id == note.id)
            .ok_or_else(|| {
                AppError::Database(DatabaseError::NotFound {
                    entity: "version",
                    id: version_id.to_owned(),
                })
            })?;

        self.repository.keep_version(&note, self.clock.now())?;
        self.notes.update(
            note_id,
            NotePatch {
                title: Some(version.title),
                content_text: Some(version.content_text),
                content_json: Some(version.content_json),
                ..NotePatch::default()
            },
        )
    }

    /// # Errors
    /// Fails when the id is malformed or the query fails.
    pub fn backlinks(&self, note_id: &str) -> AppResult<Vec<Note>> {
        self.repository.backlinks(NoteId::parse(note_id)?)
    }

    /// # Errors
    /// Fails when the query fails.
    pub fn saved_searches(&self) -> AppResult<Vec<SavedSearch>> {
        self.repository.saved_searches()
    }

    /// # Errors
    /// Fails when the text is empty or the write fails.
    pub fn save_search(&self, text: &str) -> AppResult<SavedSearch> {
        let text = text.trim();
        if text.is_empty() {
            return Err(AppError::Validation(ValidationError::Required {
                field: "text",
            }));
        }
        let search = SavedSearch {
            id: uuid::Uuid::now_v7().to_string(),
            name: text.chars().take(MAX_SAVED_SEARCH_NAME).collect(),
            text: text.to_owned(),
            created_at: self.clock.now(),
        };
        self.repository.save_search(&search)?;
        Ok(search)
    }

    /// # Errors
    /// Fails when the write fails.
    pub fn delete_saved_search(&self, id: &str) -> AppResult<()> {
        self.repository.delete_saved_search(id)
    }

    /// The note for the day that runs from `start` to `end`, made the first time
    /// it is asked for.
    ///
    /// The day's bounds come from the screen, which knows where midnight is for
    /// the person holding the phone.
    ///
    /// # Errors
    /// Fails when the bounds are backwards or the note cannot be made.
    pub fn daily_note(&self, start: i64, end: i64, title: &str) -> AppResult<Note> {
        if end <= start {
            return Err(AppError::Validation(ValidationError::Invalid {
                field: "end",
            }));
        }
        if let Some(note) = self
            .repository
            .daily_note(Timestamp::from_millis(start), Timestamp::from_millis(end))?
        {
            return Ok(note);
        }
        self.notes.create(NoteDraft {
            note_type: Some(NoteType::DailyNote),
            title: Some(title.to_owned()),
            ..NoteDraft::default()
        })
    }

    /// How each of the habits is going, as of `today`.
    ///
    /// # Errors
    /// Fails when a day or an id is malformed or the query fails.
    pub fn habits(
        &self,
        note_ids: &[String],
        today: &str,
    ) -> AppResult<HashMap<String, HabitProgress>> {
        let today = parse_day(today)?;
        let ids = note_ids
            .iter()
            .map(|id| NoteId::parse(id))
            .collect::<AppResult<Vec<_>>>()?;
        // A streak can run longer than the window shown, so the read reaches a
        // year back; the tracker itself only draws the last few weeks.
        let from = today
            .checked_sub_days(chrono::Days::new(366))
            .unwrap_or(today)
            .format("%Y-%m-%d")
            .to_string();
        let window = window_start(today).format("%Y-%m-%d").to_string();
        let mut days = self.repository.habit_days(&ids, &from)?;

        Ok(ids
            .into_iter()
            .map(|id| {
                let kept = days.remove(&id).unwrap_or_default();
                let mut state = progress(kept, today);
                state.days.retain(|day| *day >= window);
                (id.to_string(), state)
            })
            .collect())
    }

    /// # Errors
    /// Fails when the day is malformed, the note is gone, or the write fails.
    pub fn toggle_habit_day(&self, note_id: &str, day: &str) -> AppResult<bool> {
        parse_day(day)?;
        self.repository
            .toggle_habit_day(NoteId::parse(note_id)?, day, self.clock.now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::infrastructure::sqlite::{Database, SqliteLibraryRepository, SqliteNoteRepository};

    fn setup() -> LibraryUseCases {
        let clock: SharedClock = Arc::new(FixedClock::new(Timestamp::from_millis(1_000_000)));
        let database = Arc::new(Database::open_in_memory(1_000).expect("database"));
        let notes = Arc::new(NoteUseCases::new(
            Arc::new(SqliteNoteRepository::new(
                Arc::clone(&database),
                Arc::clone(&clock),
            )),
            Arc::clone(&clock),
        ));
        LibraryUseCases::new(
            Arc::new(SqliteLibraryRepository::new(database)),
            notes,
            clock,
        )
    }

    #[test]
    fn an_edit_keeps_the_previous_text_and_it_can_be_put_back() {
        let library = setup();
        let note = library
            .notes
            .create(NoteDraft {
                content_text: Some("первая".to_owned()),
                ..NoteDraft::default()
            })
            .expect("note");
        let id = note.id.to_string();

        library
            .notes
            .update(
                &id,
                NotePatch {
                    content_text: Some("вторая".to_owned()),
                    ..NotePatch::default()
                },
            )
            .expect("edits");

        let versions = library.versions(&id).expect("lists");
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].content_text, "первая");

        let restored = library
            .restore_version(&id, &versions[0].id)
            .expect("restores");
        assert_eq!(restored.content_text, "первая");
        // Going back kept what was there, so it can be undone too.
        assert_eq!(library.versions(&id).expect("lists").len(), 2);
    }

    #[test]
    fn a_link_in_the_document_shows_up_as_a_backlink() {
        let library = setup();
        let target = library.notes.create(NoteDraft::default()).expect("target");
        let source = library.notes.create(NoteDraft::default()).expect("source");
        let document = format!(
            r#"{{"type":"doc","content":[{{"type":"text","marks":[{{"type":"link","attrs":{{"href":"note://{}"}}}}]}}]}}"#,
            target.id
        );
        library
            .notes
            .update(
                &source.id.to_string(),
                NotePatch {
                    content_json: Some(Some(document)),
                    ..NotePatch::default()
                },
            )
            .expect("links");

        let back = library.backlinks(&target.id.to_string()).expect("reads");
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].id, source.id);
    }

    #[test]
    fn the_day_s_note_is_made_once() {
        let library = setup();
        let first = library
            .daily_note(0, 2_000_000, "26 ноября")
            .expect("makes");
        let again = library
            .daily_note(0, 2_000_000, "26 ноября")
            .expect("finds");
        assert_eq!(first.id, again.id);
        assert_eq!(first.note_type, NoteType::DailyNote);
    }

    #[test]
    fn a_habit_day_toggles_and_counts() {
        let library = setup();
        let habit = library.notes.create(NoteDraft::default()).expect("habit");
        let id = habit.id.to_string();

        assert!(library.toggle_habit_day(&id, "2026-11-25").expect("marks"));
        assert!(library.toggle_habit_day(&id, "2026-11-26").expect("marks"));
        let state = library
            .habits(std::slice::from_ref(&id), "2026-11-26")
            .expect("reads");
        assert_eq!(state[&id].streak, 2);

        assert!(!library
            .toggle_habit_day(&id, "2026-11-26")
            .expect("unmarks"));
    }

    #[test]
    fn a_saved_search_needs_words() {
        let library = setup();
        assert!(library.save_search("   ").is_err());
        let saved = library.save_search("молоко").expect("saves");
        assert_eq!(
            library.saved_searches().expect("lists"),
            vec![saved.clone()]
        );
        library.delete_saved_search(&saved.id).expect("deletes");
        assert!(library.saved_searches().expect("lists").is_empty());
    }
}
