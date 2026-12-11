import { useQuery } from "@tanstack/react-query";
import type { Editor } from "@tiptap/react";
import { useEditorState } from "@tiptap/react";
import { FileText } from "lucide-react";

import { noteLinkHref } from "@/features/library/api";
import { listNotes } from "@/features/notes/api";
import { useT } from "@/shared/i18n";
import type { NoteId } from "@/shared/types/ids";

/** `[[` and whatever has been typed after it on the same line. */
const OPENER = /\[\[([^[\]\n]{0,60})$/;

const SHOWN = 6;

interface Query {
  readonly text: string;
  readonly from: number;
  readonly to: number;
}

/** The `[[…` being typed right before the caret, if there is one. */
function queryAt(editor: Editor): Query | null {
  const { selection } = editor.state;
  if (!selection.empty) {
    return null;
  }
  const { $from } = selection;
  const before = $from.parent.textBetween(0, $from.parentOffset, undefined, "￼");
  const match = OPENER.exec(before);
  if (match === null) {
    return null;
  }
  return {
    text: match[1] ?? "",
    from: $from.pos - match[0].length,
    to: $from.pos,
  };
}

/**
 * Linking one note to another by typing `[[`.
 *
 * The list sits at the bottom of the window, which on Android is the top of the
 * keyboard — where the eyes already are while typing. Picking a note replaces
 * the `[[…` with the note's title, linked; the note being linked to then lists
 * this one under «Ссылаются сюда».
 */
export function NoteLinkPicker({
  editor,
  self,
}: {
  readonly editor: Editor;
  readonly self: NoteId;
}): React.JSX.Element | null {
  const t = useT();
  const query = useEditorState({ editor, selector: ({ editor: current }) => queryAt(current) });

  const candidates = useQuery({
    queryKey: ["notes", "link-candidates"],
    queryFn: () => listNotes({ scope: "all_except_trash", sort: "updated_desc", limit: 300 }),
    enabled: query !== null,
  });

  if (query === null) {
    return null;
  }

  const needle = query.text.trim().toLocaleLowerCase();
  const matches = (candidates.data?.items ?? [])
    .filter((note) => note.id !== self && note.title !== "")
    .filter((note) => needle === "" || note.title.toLocaleLowerCase().includes(needle))
    .slice(0, SHOWN);

  const pick = (id: NoteId, title: string): void => {
    editor
      .chain()
      .focus()
      .deleteRange({ from: query.from, to: query.to })
      .insertContent([
        { type: "text", text: title, marks: [{ type: "link", attrs: { href: noteLinkHref(id) } }] },
        // A plain space after it, so what is typed next is not part of the link.
        { type: "text", text: " " },
      ])
      .run();
  };

  return (
    <div
      role="listbox"
      aria-label={t("links.pick")}
      className="bg-surface-raised fixed inset-x-3 bottom-[calc(0.5rem+env(safe-area-inset-bottom))] z-40 mx-auto flex max-w-md flex-col gap-1 rounded-2xl p-2 shadow-2xl"
    >
      <p className="text-content-muted px-2 pt-1 text-xs">{t("links.pick")}</p>
      {matches.length === 0 && (
        <p className="text-content-muted px-2 py-2 text-sm">{t("links.none")}</p>
      )}
      {matches.map((note) => (
        <button
          key={note.id}
          type="button"
          role="option"
          aria-selected={false}
          // Taking focus would close the keyboard and lose the caret.
          onMouseDown={(event) => {
            event.preventDefault();
          }}
          onClick={() => {
            pick(note.id, note.title);
          }}
          className="hover:bg-surface-sunken flex min-h-11 items-center gap-2 rounded-xl px-2 text-left text-sm"
        >
          <FileText className="text-content-muted size-4 shrink-0" />
          <span className="truncate">{note.title}</span>
        </button>
      ))}
    </div>
  );
}
