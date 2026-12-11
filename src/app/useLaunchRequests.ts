import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";

import { addAttachment, isImage } from "@/features/attachments/api";
import { openDailyNote } from "@/features/library/api";
import { createNote, updateNote, type Note } from "@/features/notes/api";
import { useLanguage } from "@/shared/i18n";
import { fileOf, takeLaunch, type LaunchRequest } from "@/shared/platform/launch";
import { noteId, type NoteId } from "@/shared/types/ids";

const URL_LINE = /^https?:\/\/\S+$/i;

/**
 * A shared text as a document: one paragraph per line, a line that is only an
 * address made a link — which is what the editor would have done had it been
 * pasted, and what makes the link preview appear.
 */
function documentOf(text: string): string {
  const content = text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .map((line) => {
      if (line === "") {
        return { type: "paragraph" };
      }
      const marks = URL_LINE.test(line) ? [{ type: "link", attrs: { href: line } }] : undefined;
      return {
        type: "paragraph",
        content: [{ type: "text", text: line, ...(marks === undefined ? {} : { marks }) }],
      };
    });
  return JSON.stringify({ type: "doc", content });
}

async function noteFromShare(share: NonNullable<LaunchRequest["share"]>): Promise<Note> {
  const text = share.text.trim();
  let note = await createNote({
    title: share.subject.trim(),
    ...(text === "" ? {} : { contentText: text, contentJson: documentOf(text) }),
  });
  let cover: string | null = null;
  for (const shared of share.files) {
    const attachment = await addAttachment(note.id, fileOf(shared));
    if (cover === null && isImage(attachment) && attachment.hasThumbnail) {
      cover = attachment.id;
    }
  }
  if (cover !== null) {
    note = await updateNote(note.id, { background: cover });
  }
  return note;
}

/**
 * Collects what the app was opened with — «Поделиться», the widget, the
 * quick-settings tile — and turns it into the note it is about.
 *
 * Asked on mount, which covers a cold start, and whenever the app comes back
 * to the front, which covers a share into an app already running. The plugin
 * forgets each request once it has been asked, so nothing happens twice.
 */
export function useLaunchRequests(onOpen: (id: NoteId) => void): void {
  const client = useQueryClient();
  const [language] = useLanguage();
  // Read through a ref so the listener registered once still opens notes the
  // way the latest render would.
  const open = useRef(onOpen);
  open.current = onOpen;
  const locale = useRef(language);
  locale.current = language;

  useEffect(() => {
    let stopped = false;

    const land = (note: Note): void => {
      client.setQueryData(["note", note.id], note);
      void client.invalidateQueries({ queryKey: ["notes"] });
      if (!stopped) {
        open.current(note.id);
      }
    };

    const collect = async (): Promise<void> => {
      const request = await takeLaunch();
      switch (request.kind) {
        case "open_note":
          if (request.noteId !== undefined && request.noteId !== "") {
            open.current(noteId(request.noteId));
          }
          return;
        case "new_note":
          land(await createNote({}));
          return;
        case "today": {
          const now = new Date();
          land(
            await openDailyNote(
              now,
              now.toLocaleDateString(locale.current, {
                day: "numeric",
                month: "long",
                year: "numeric",
              }),
            ),
          );
          return;
        }
        case "share":
          if (request.share !== undefined) {
            land(await noteFromShare(request.share));
          }
          return;
        case undefined:
          return;
      }
    };

    const run = (): void => {
      collect().catch(() => {
        // Off-device, or the share could not be read. The app still opens to
        // its list; nothing half-made is left on screen.
      });
    };

    run();
    const onVisibility = (): void => {
      if (document.visibilityState === "visible") {
        run();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      stopped = true;
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [client]);
}
