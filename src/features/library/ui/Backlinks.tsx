import { useQuery } from "@tanstack/react-query";
import { CornerDownRight } from "lucide-react";

import { useT } from "@/shared/i18n";
import type { NoteId } from "@/shared/types/ids";

import { listBacklinks } from "../api";

/**
 * «Ссылаются сюда»: the notes that link to this one with `[[…]]`.
 *
 * Shown only when there are some. A link goes one way when written, and this
 * is what makes it walkable both ways.
 */
export function Backlinks({
  noteId,
  onOpen,
}: {
  readonly noteId: NoteId;
  readonly onOpen: (id: NoteId) => void;
}): React.JSX.Element | null {
  const t = useT();
  const backlinks = useQuery({
    queryKey: ["backlinks", noteId],
    queryFn: () => listBacklinks(noteId),
  });

  const items = backlinks.data ?? [];
  if (items.length === 0) {
    return null;
  }

  return (
    <section aria-label={t("links.backlinks")} className="flex flex-col gap-2 pt-4">
      <h3 className="text-content-muted text-sm font-medium">{t("links.backlinks")}</h3>
      <ul className="flex flex-col gap-1.5">
        {items.map((note) => (
          <li key={note.id}>
            <button
              type="button"
              onClick={() => {
                onOpen(note.id);
              }}
              data-panel=""
              className="bg-content/5 flex min-h-11 w-full items-center gap-2 rounded-xl px-3 text-left text-sm"
            >
              <CornerDownRight className="size-4 shrink-0 opacity-60" />
              <span className="truncate">
                {note.title === "" ? t("common.untitled") : note.title}
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
