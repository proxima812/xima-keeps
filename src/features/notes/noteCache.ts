import type { QueryClient } from "@tanstack/react-query";

import type { NoteId } from "@/shared/types/ids";

import { getNote, type Note, type UpdateNoteRequest } from "./api";

/**
 * The cached copy of one open note.
 *
 * The editor seeds its fields from this copy exactly once, when it mounts, so
 * the copy has to be the note as the user last left it — not as it was read the
 * first time it was opened. It used to be the latter: the save went to the core
 * and the cache kept the old body, so opening a note again within a few minutes
 * showed what it said before (for a new note, nothing at all), and the next
 * keystroke would have saved that old body over the new one.
 */
export function noteKey(id: NoteId): readonly ["note", NoteId] {
  return ["note", id];
}

/** Writes a patch into the cached note the moment it is queued for saving. */
export function writeDraft(client: QueryClient, id: NoteId, patch: UpdateNoteRequest): void {
  client.setQueryData<Note | null>(noteKey(id), (current) =>
    current == null
      ? current
      : {
          ...current,
          ...(patch.title === undefined ? {} : { title: patch.title }),
          ...(patch.contentText === undefined ? {} : { contentText: patch.contentText }),
          ...(patch.contentJson === undefined ? {} : { contentJson: patch.contentJson }),
          ...(patch.color === undefined ? {} : { color: patch.color }),
          ...(patch.background === undefined ? {} : { background: patch.background }),
          ...(patch.isPinned === undefined ? {} : { isPinned: patch.isPinned }),
          ...(patch.isLocked === undefined ? {} : { isLocked: patch.isLocked }),
        },
  );
}

/**
 * Takes the core's answer to a save, keeping the fields the cache already has.
 *
 * Saves can overlap — one in flight while the next is queued — and the answer
 * to the earlier one must not put back text the later one has already changed.
 * The cache always holds the newest local values (see `writeDraft`), so only
 * what the core alone decides is taken from the answer.
 */
export function writeSaved(client: QueryClient, saved: Note): void {
  client.setQueryData<Note | null>(noteKey(saved.id), (current) =>
    current == null
      ? saved
      : {
          ...saved,
          title: current.title,
          contentText: current.contentText,
          contentJson: current.contentJson,
          color: current.color,
          background: current.background,
          isPinned: current.isPinned,
          isLocked: current.isLocked,
        },
  );
}

/**
 * Starts reading a note before it is opened — on the finger going down rather
 * than coming up, which is the hundred-odd milliseconds a tap takes.
 */
export function prefetchNote(client: QueryClient, id: NoteId): void {
  void client.prefetchQuery({ queryKey: noteKey(id), queryFn: () => getNote(id) });
}
