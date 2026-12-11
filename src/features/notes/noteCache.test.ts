import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";

import type { Note } from "./api";
import { noteKey, writeDraft, writeSaved } from "./noteCache";

const note: Note = {
  id: "note_1" as Note["id"],
  noteType: "text",
  title: "",
  contentText: "",
  contentJson: null,
  color: null,
  background: null,
  isPinned: false,
  isFavorite: false,
  isArchived: false,
  isReadonly: false,
  isLocked: false,
  position: 0,
  wordCount: 0,
  charCount: 0,
  revision: 1,
  createdAt: 0,
  updatedAt: 0,
  deletedAt: null,
};

describe("the cached note", () => {
  it("holds what was typed, so reopening the note does not show it empty", () => {
    const client = new QueryClient();
    client.setQueryData(noteKey(note.id), note);

    writeDraft(client, note.id, { title: "Покупки", contentText: "молоко" });

    expect(client.getQueryData<Note>(noteKey(note.id))).toMatchObject({
      title: "Покупки",
      contentText: "молоко",
    });
  });

  it("does not let the answer to an earlier save put back older text", () => {
    const client = new QueryClient();
    client.setQueryData(noteKey(note.id), note);

    writeDraft(client, note.id, { contentText: "молоко" });
    writeDraft(client, note.id, { contentText: "молоко и хлеб" });
    // The answer to the first save arrives after the second was queued.
    writeSaved(client, { ...note, contentText: "молоко", revision: 2 });

    expect(client.getQueryData<Note>(noteKey(note.id))).toMatchObject({
      contentText: "молоко и хлеб",
      revision: 2,
    });
  });
});
