import { z } from "zod";

import { noteSchema, noteSummarySchema, type Note, type NoteSummary } from "@/features/notes/api";
import { callCommand } from "@/shared/api/command";
import type { NoteId } from "@/shared/types/ids";

// ------------------------------------------------------------ versions --

export const noteVersionSchema = z.object({
  id: z.string().min(1),
  title: z.string(),
  contentText: z.string(),
  createdAt: z.number().int(),
});

export type NoteVersion = z.infer<typeof noteVersionSchema>;

/** Newest first. A version is what the note said before an edit began. */
export async function listVersions(noteId: NoteId): Promise<NoteVersion[]> {
  return callCommand("notes_versions", z.array(noteVersionSchema), { noteId });
}

/** Puts a version back; what the note says now is kept as a version first. */
export async function restoreVersion(noteId: NoteId, versionId: string): Promise<Note> {
  return callCommand("notes_version_restore", noteSchema, { noteId, versionId });
}

// ----------------------------------------------------------- backlinks --

export async function listBacklinks(noteId: NoteId): Promise<NoteSummary[]> {
  return callCommand("notes_backlinks", z.array(noteSummarySchema), { noteId });
}

/** How a link to another note is written in a document. */
export const NOTE_LINK_PREFIX = "note://";

export function noteLinkHref(id: NoteId): string {
  return `${NOTE_LINK_PREFIX}${id}`;
}

// ---------------------------------------------------------- daily note --

/**
 * Today's note, made the first time it is asked for.
 *
 * Midnight is worked out here, on the phone, where the person's day is; the
 * core only finds a note made between the two instants.
 */
export async function openDailyNote(now: Date, title: string): Promise<Note> {
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const end = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  return callCommand("notes_daily", noteSchema, {
    start: start.getTime(),
    end: end.getTime(),
    title,
  });
}

// ------------------------------------------------------- saved searches --

export const savedSearchSchema = z.object({
  id: z.string().min(1),
  name: z.string(),
  text: z.string(),
});

export type SavedSearch = z.infer<typeof savedSearchSchema>;

export async function listSavedSearches(): Promise<SavedSearch[]> {
  return callCommand("saved_searches_list", z.array(savedSearchSchema));
}

export async function saveSearch(text: string): Promise<SavedSearch> {
  return callCommand("saved_searches_save", savedSearchSchema, { text });
}

export async function deleteSavedSearch(id: string): Promise<null> {
  return callCommand("saved_searches_delete", z.null(), { id });
}

// -------------------------------------------------------------- habits --

export const habitProgressSchema = z.object({
  streak: z.number().int(),
  doneToday: z.boolean(),
  /** Kept days in the last five weeks, newest first, as `YYYY-MM-DD`. */
  days: z.array(z.string()),
});

export type HabitProgress = z.infer<typeof habitProgressSchema>;

/** The person's own calendar date, as the core stores a kept day. */
export function dayKey(date: Date): string {
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${String(date.getFullYear())}-${month}-${day}`;
}

export async function habitsProgress(
  noteIds: readonly NoteId[],
  today: Date,
): Promise<Record<string, HabitProgress>> {
  if (noteIds.length === 0) {
    return {};
  }
  return callCommand("habits_progress", z.record(z.string(), habitProgressSchema), {
    noteIds: [...noteIds],
    today: dayKey(today),
  });
}

/** Marks a day kept or unmarks it; answers whether it is kept now. */
export async function toggleHabitDay(noteId: NoteId, day: string): Promise<boolean> {
  return callCommand("habits_toggle_day", z.boolean(), { noteId, day });
}
