//! Filing notes: tags.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use crate::domain::clock::SharedClock;
use crate::domain::ids::{NoteId, TagId};
use crate::domain::organisation::{LabelName, OrganisationRepository, Tag};
use crate::error::AppResult;

/// Keeps the first of each id and drops the repeats.
///
/// The frontend sends the list the user is looking at, and a list can name the
/// same label twice; making that a set here means every repository is handed
/// one, instead of each having to survive the repeat on its own.
fn as_set<T: Copy + Eq + Hash>(ids: Vec<T>) -> Vec<T> {
    let mut seen = HashSet::with_capacity(ids.len());
    let mut set = ids;
    set.retain(|id| seen.insert(*id));
    set
}

pub struct OrganisationUseCases {
    organisation: Arc<dyn OrganisationRepository>,
    clock: SharedClock,
}

impl OrganisationUseCases {
    #[must_use]
    pub fn new(organisation: Arc<dyn OrganisationRepository>, clock: SharedClock) -> Self {
        Self {
            organisation,
            clock,
        }
    }

    /// # Errors
    /// Fails on a database error.
    pub fn tags(&self) -> AppResult<Vec<Tag>> {
        self.organisation.tags()
    }

    /// Finds a tag by name or creates it.
    ///
    /// The name is checked and folded here rather than in the repository, so
    /// that what the user is promised — a trimmed label, a length a chip can
    /// show, `#Работа` and `#работа` as one tag — holds whoever stores it.
    ///
    /// # Errors
    /// Fails on validation or a database error.
    /// Paints a tag with one of the UI's palettes, or clears it.
    ///
    /// The core keeps the id as given but refuses anything that is not a short
    /// plain word: it is a class name on the other side, not free text.
    ///
    /// # Errors
    /// Fails when the id or the colour is malformed or the tag is gone.
    pub fn set_tag_color(&self, id: &str, color: Option<&str>) -> AppResult<Tag> {
        let id = TagId::parse(id)?;
        let color = color.map(str::trim).filter(|color| !color.is_empty());
        if let Some(color) = color {
            let plain =
                color.len() <= 32 && color.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            if !plain {
                return Err(crate::error::AppError::Validation(
                    crate::error::ValidationError::Invalid { field: "color" },
                ));
            }
        }
        self.organisation.set_tag_color(id, color, self.clock.now())
    }

    pub fn ensure_tag(&self, name: &str) -> AppResult<Tag> {
        let name = LabelName::new(name, "name")?;
        self.organisation.ensure_tag(&name, self.clock.now())
    }

    /// # Errors
    /// Fails for a malformed identifier, for a tag that does not exist, or on a
    /// database error.
    pub fn delete_tag(&self, id: &str) -> AppResult<()> {
        self.organisation.delete_tag(TagId::parse(id)?)
    }

    /// # Errors
    /// Fails for a malformed identifier or on a database error.
    pub fn tags_of_note(&self, note_id: &str) -> AppResult<Vec<Tag>> {
        self.organisation.tags_of_note(NoteId::parse(note_id)?)
    }

    /// The tags of a whole list of notes, for the chips under each card.
    ///
    /// Takes parsed ids rather than strings: the caller is the note list, which
    /// already holds notes the core itself handed it.
    ///
    /// # Errors
    /// Fails on a database error.
    pub fn tags_of_notes(&self, notes: &[NoteId]) -> AppResult<HashMap<NoteId, Vec<Tag>>> {
        self.organisation.tags_of_notes(notes)
    }

    /// Replaces the whole set of tags on a note.
    ///
    /// The set is sent rather than a change to it: adding and removing are the
    /// same edit from the core's side, and a list that arrives whole cannot go
    /// out of step with the one the user is looking at. A tag named twice in
    /// that list is one tag.
    ///
    /// # Errors
    /// Fails for a malformed identifier, for a tag that does not exist, or on a
    /// database error.
    pub fn set_note_tags(&self, note_id: &str, tags: &[String]) -> AppResult<Vec<Tag>> {
        let note_id = NoteId::parse(note_id)?;
        let ids = as_set(
            tags.iter()
                .map(|id| TagId::parse(id))
                .collect::<AppResult<Vec<_>>>()?,
        );
        self.organisation
            .set_note_tags(note_id, &ids, self.clock.now())?;
        self.organisation.tags_of_note(note_id)
    }
}

#[cfg(test)]
mod tests {
    use parking_lot::Mutex;

    use crate::domain::clock::{FixedClock, Timestamp};
    use crate::domain::organisation::MAX_LABEL;
    use crate::error::{AppError, DatabaseError};

    use super::*;

    fn not_found(entity: &'static str, id: &impl ToString) -> AppError {
        AppError::Database(DatabaseError::NotFound {
            entity,
            id: id.to_string(),
        })
    }

    /// Stands in for the database, and keeps the same promises the trait makes:
    /// tags are matched by their folded name, a set that repeats an id makes
    /// one link, an id that names nothing is refused rather than written, a
    /// label that goes away takes its links with it, and the notes themselves
    /// are never written to from here.
    #[derive(Default)]
    struct FakeOrganisation {
        tags: Mutex<Vec<Tag>>,
        note_tags: Mutex<Vec<(NoteId, TagId)>>,
        /// A stand-in for the `notes` table, so a test can say what deleting a
        /// label did *not* do.
        notes: Mutex<Vec<(NoteId, String)>>,
        /// Every method the use cases reached, in order.
        calls: Mutex<Vec<&'static str>>,
    }

    impl FakeOrganisation {
        fn add_note(&self, title: &str) -> NoteId {
            let id = NoteId::new();
            self.notes.lock().push((id, title.to_owned()));
            id
        }
    }

    impl OrganisationRepository for FakeOrganisation {
        fn tags(&self) -> AppResult<Vec<Tag>> {
            self.calls.lock().push("tags");
            Ok(self.tags.lock().clone())
        }

        fn ensure_tag(&self, name: &LabelName, _now: Timestamp) -> AppResult<Tag> {
            self.calls.lock().push("ensure_tag");
            let mut tags = self.tags.lock();
            if let Some(existing) = tags
                .iter()
                .find(|tag| tag.name.to_lowercase() == name.folded())
            {
                return Ok(existing.clone());
            }
            let tag = Tag {
                id: TagId::new(),
                name: name.display().to_owned(),
                usage_count: 0,
                color: None,
            };
            tags.push(tag.clone());
            Ok(tag)
        }

        fn set_tag_color(&self, id: TagId, color: Option<&str>, _now: Timestamp) -> AppResult<Tag> {
            let mut tags = self.tags.lock();
            let tag = tags.iter_mut().find(|tag| tag.id == id).ok_or_else(|| {
                AppError::Validation(crate::error::ValidationError::Invalid { field: "id" })
            })?;
            tag.color = color.map(str::to_owned);
            Ok(tag.clone())
        }

        fn delete_tag(&self, id: TagId) -> AppResult<()> {
            self.calls.lock().push("delete_tag");
            let mut tags = self.tags.lock();
            let before = tags.len();
            tags.retain(|tag| tag.id != id);
            if tags.len() == before {
                return Err(not_found("tag", &id));
            }
            self.note_tags.lock().retain(|(_, tag)| *tag != id);
            Ok(())
        }

        fn tags_of_note(&self, note_id: NoteId) -> AppResult<Vec<Tag>> {
            self.calls.lock().push("tags_of_note");
            let links = self.note_tags.lock();
            Ok(self
                .tags
                .lock()
                .iter()
                .filter(|tag| {
                    links
                        .iter()
                        .any(|(note, id)| *note == note_id && *id == tag.id)
                })
                .cloned()
                .collect())
        }

        fn tags_of_notes(&self, notes: &[NoteId]) -> AppResult<HashMap<NoteId, Vec<Tag>>> {
            self.calls.lock().push("tags_of_notes");
            let mut by_note = HashMap::new();
            for note_id in notes {
                let tags = self.tags_of_note(*note_id)?;
                if !tags.is_empty() {
                    by_note.insert(*note_id, tags);
                }
            }
            Ok(by_note)
        }

        fn set_note_tags(&self, note_id: NoteId, tags: &[TagId], _now: Timestamp) -> AppResult<()> {
            self.calls.lock().push("set_note_tags");
            let known = self.tags.lock();
            if let Some(missing) = tags
                .iter()
                .find(|id| !known.iter().any(|tag| tag.id == **id))
            {
                return Err(not_found("tag", missing));
            }
            drop(known);
            let mut links = self.note_tags.lock();
            links.retain(|(note, _)| *note != note_id);
            links.extend(tags.iter().map(|tag| (note_id, *tag)));
            Ok(())
        }
    }

    fn fixture() -> (OrganisationUseCases, Arc<FakeOrganisation>) {
        let repository = Arc::new(FakeOrganisation::default());
        let clock: SharedClock = Arc::new(FixedClock::new(Timestamp::from_millis(1_000)));
        (
            OrganisationUseCases::new(
                Arc::clone(&repository) as Arc<dyn OrganisationRepository>,
                clock,
            ),
            repository,
        )
    }

    #[test]
    fn setting_the_tags_of_a_note_replaces_rather_than_adds() {
        let (organisation, repository) = fixture();
        let note = repository.add_note("Заметка");
        let work = organisation.ensure_tag("работа").expect("creates");
        let home = organisation.ensure_tag("дом").expect("creates");

        organisation
            .set_note_tags(&note.to_string(), &[work.id.to_string()])
            .expect("sets");
        let remaining = organisation
            .set_note_tags(&note.to_string(), &[home.id.to_string()])
            .expect("replaces");

        assert_eq!(
            remaining,
            vec![home],
            "the list arrives whole, so what is missing from it is meant to go"
        );
    }

    #[test]
    fn setting_an_empty_list_of_tags_takes_them_all_off() {
        let (organisation, repository) = fixture();
        let note = repository.add_note("Заметка");
        let work = organisation.ensure_tag("работа").expect("creates");
        organisation
            .set_note_tags(&note.to_string(), &[work.id.to_string()])
            .expect("sets");

        let remaining = organisation
            .set_note_tags(&note.to_string(), &[])
            .expect("clears");

        assert!(remaining.is_empty());
    }

    #[test]
    fn a_tag_typed_in_another_case_is_the_same_tag() {
        let (organisation, _repository) = fixture();

        let first = organisation.ensure_tag("Работа").expect("creates");
        let second = organisation.ensure_tag("работа").expect("finds");

        assert_eq!(
            first.id, second.id,
            "one tag, not two that look identical in every list the user sees"
        );
        assert_eq!(organisation.tags().expect("reads").len(), 1);
    }

    #[test]
    fn a_tag_typed_with_stray_spaces_is_the_same_tag() {
        let (organisation, _repository) = fixture();

        let first = organisation.ensure_tag("работа").expect("creates");
        let second = organisation.ensure_tag("  работа  ").expect("finds");

        assert_eq!(first.id, second.id);
    }

    #[test]
    fn deleting_a_tag_takes_the_label_off_the_note_but_not_the_note() {
        let (organisation, repository) = fixture();
        let note = repository.add_note("Заметка");
        let work = organisation.ensure_tag("работа").expect("creates");
        organisation
            .set_note_tags(&note.to_string(), &[work.id.to_string()])
            .expect("sets");
        let notes_before = repository.notes.lock().clone();

        organisation
            .delete_tag(&work.id.to_string())
            .expect("deletes");

        assert!(organisation.tags().expect("reads").is_empty());
        assert!(organisation
            .tags_of_note(&note.to_string())
            .expect("reads")
            .is_empty());
        assert_eq!(
            *repository.notes.lock(),
            notes_before,
            "a label is a label; removing it must not remove what wore it"
        );
    }

    #[test]
    fn a_tag_id_that_is_not_an_identifier_never_reaches_the_repository() {
        let (organisation, repository) = fixture();

        let error = organisation
            .delete_tag("tag-1")
            .expect_err("a plain word is not an id");

        assert_eq!(error.code(), "validation_invalid");
        assert!(
            repository.calls.lock().is_empty(),
            "malformed input is refused before anything can be written"
        );
    }

    #[test]
    fn a_note_id_that_is_not_an_identifier_never_reaches_the_repository() {
        let (organisation, repository) = fixture();

        for error in [
            organisation
                .tags_of_note("note-1")
                .expect_err("must refuse"),
            organisation
                .set_note_tags("note-1", &[])
                .expect_err("must refuse"),
        ] {
            assert_eq!(error.code(), "validation_invalid");
        }
        assert!(repository.calls.lock().is_empty());
    }

    #[test]
    fn one_malformed_tag_id_leaves_the_whole_set_as_it_was() {
        let (organisation, repository) = fixture();
        let note = repository.add_note("Заметка");
        let work = organisation.ensure_tag("работа").expect("creates");
        organisation
            .set_note_tags(&note.to_string(), &[work.id.to_string()])
            .expect("sets");
        repository.calls.lock().clear();

        let error = organisation
            .set_note_tags(
                &note.to_string(),
                &[work.id.to_string(), "not-a-tag".to_owned()],
            )
            .expect_err("must refuse");

        assert_eq!(error.code(), "validation_invalid");
        assert!(
            !repository.calls.lock().contains(&"set_note_tags"),
            "a set that is only half understood must not be written at all"
        );
        assert_eq!(
            organisation.tags_of_note(&note.to_string()).expect("reads"),
            vec![work]
        );
    }

    #[test]
    fn deleting_a_tag_that_is_not_there_is_reported_rather_than_passed_over() {
        let (organisation, _repository) = fixture();
        let absent = TagId::new();

        let error = organisation
            .delete_tag(&absent.to_string())
            .expect_err("nothing to delete");

        assert_eq!(error.code(), "not_found");
        assert!(
            error.to_string().contains(&absent.to_string()),
            "the error names the id that was missed"
        );
    }

    #[test]
    fn deleting_the_same_tag_twice_succeeds_only_once() {
        let (organisation, _repository) = fixture();
        let work = organisation.ensure_tag("работа").expect("creates");

        organisation
            .delete_tag(&work.id.to_string())
            .expect("deletes");
        let error = organisation
            .delete_tag(&work.id.to_string())
            .expect_err("already gone");

        assert_eq!(error.code(), "not_found");
    }

    #[test]
    fn a_tag_that_does_not_exist_leaves_the_whole_set_as_it_was() {
        let (organisation, repository) = fixture();
        let note = repository.add_note("Заметка");
        let work = organisation.ensure_tag("работа").expect("creates");
        organisation
            .set_note_tags(&note.to_string(), &[work.id.to_string()])
            .expect("sets");
        let absent = TagId::new();

        let error = organisation
            .set_note_tags(
                &note.to_string(),
                &[work.id.to_string(), absent.to_string()],
            )
            .expect_err("must refuse");

        assert_eq!(error.code(), "not_found");
        assert!(
            error.to_string().contains(&absent.to_string()),
            "the error names the tag that is missing, not the set"
        );
        assert_eq!(
            organisation.tags_of_note(&note.to_string()).expect("reads"),
            vec![work],
            "a set that is only half known must not be written at all"
        );
    }

    #[test]
    fn a_tag_without_a_name_is_refused() {
        let (organisation, repository) = fixture();

        let error = organisation.ensure_tag("").expect_err("must refuse");

        assert_eq!(error.code(), "validation_required");
        assert!(organisation.tags().expect("reads").is_empty());
        assert!(!repository.calls.lock().contains(&"ensure_tag"));
    }

    #[test]
    fn a_label_too_long_to_show_never_reaches_the_repository() {
        let (organisation, repository) = fixture();
        let long = "я".repeat(MAX_LABEL + 1);

        let error = organisation.ensure_tag(&long).expect_err("must refuse");

        assert_eq!(error.code(), "validation_too_long");
        assert!(repository.calls.lock().is_empty());
    }

    #[test]
    fn a_tag_named_twice_in_a_set_is_filed_once() {
        let (organisation, repository) = fixture();
        let note = repository.add_note("Заметка");
        let work = organisation.ensure_tag("работа").expect("creates");

        let on_note = organisation
            .set_note_tags(
                &note.to_string(),
                &[work.id.to_string(), work.id.to_string()],
            )
            .expect("a repeat is not an error");

        assert_eq!(on_note, vec![work]);
        assert_eq!(
            repository.note_tags.lock().len(),
            1,
            "the repository is handed a set, so it never has to fold one itself"
        );
    }

    #[test]
    fn a_set_keeps_the_order_it_arrived_in_when_repeats_are_dropped() {
        let (organisation, repository) = fixture();
        let note = repository.add_note("Заметка");
        let work = organisation.ensure_tag("работа").expect("creates");
        let home = organisation.ensure_tag("дом").expect("creates");

        organisation
            .set_note_tags(
                &note.to_string(),
                &[
                    work.id.to_string(),
                    home.id.to_string(),
                    work.id.to_string(),
                ],
            )
            .expect("sets");

        assert_eq!(
            *repository.note_tags.lock(),
            vec![(note, work.id), (note, home.id)],
            "the first mention is the one that stays"
        );
    }
}
