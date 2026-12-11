-- A note behind the device's own lock, and the days a habit was kept.
--
-- `is_locked` is a gate, not encryption: the text stays in this database as it
-- always was, and what changes is that the app asks for a fingerprint or the
-- screen lock before showing it, keeps it out of search, and draws its card
-- without a preview. Someone with the phone unlocked in hand and a debugger
-- attached can still read it; someone glancing over a shoulder cannot.

ALTER TABLE notes ADD COLUMN is_locked INTEGER NOT NULL DEFAULT 0 CHECK (is_locked IN (0, 1));

-- One row per kept day. The day is the person's own calendar date, written by
-- the app as `YYYY-MM-DD`, not an instant: «I meditated on Tuesday» must stay
-- Tuesday after a flight across three time zones.
CREATE TABLE habit_checks (
    note_id    TEXT    NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
    day        TEXT    NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (note_id, day),
    CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')
) WITHOUT ROWID;
