import { useQuery } from "@tanstack/react-query";
import { History, RotateCcw } from "lucide-react";
import { useState } from "react";

import { describeError } from "@/shared/api/errors";
import { useLanguage, useT } from "@/shared/i18n";
import type { NoteId } from "@/shared/types/ids";

import { listVersions } from "../api";

/**
 * What the note said before, newest first.
 *
 * A version is kept when an edit begins after ten quiet minutes, so each entry
 * is the note as it stood before one sitting of changes. Tapping one shows it;
 * putting it back keeps what is there now as a version of its own.
 */
export function VersionsPanel({
  noteId,
  busy,
  onRestore,
}: {
  readonly noteId: NoteId;
  readonly busy: boolean;
  readonly onRestore: (versionId: string) => void;
}): React.JSX.Element {
  const t = useT();
  const [language] = useLanguage();
  const [open, setOpen] = useState<string | null>(null);
  const versions = useQuery({
    queryKey: ["versions", noteId],
    queryFn: () => listVersions(noteId),
  });
  const when = new Intl.DateTimeFormat(language, {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });

  return (
    <section
      aria-label={t("versions.title")}
      data-panel=""
      className="bg-surface-sunken flex flex-col gap-2 rounded-2xl p-4"
    >
      <h3 className="text-content-muted flex items-center gap-2 text-sm font-medium">
        <History className="size-4" />
        {t("versions.title")}
      </h3>
      {versions.isPending && <p className="text-content-muted text-sm">{t("common.loading")}</p>}
      {versions.error !== null && (
        <p className="text-danger text-sm">{describeError(versions.error, t)}</p>
      )}
      {versions.data?.length === 0 && (
        <p className="text-content-muted text-sm">{t("versions.empty")}</p>
      )}
      <ul className="flex max-h-80 flex-col gap-2 overflow-y-auto">
        {versions.data?.map((version) => {
          const expanded = open === version.id;
          return (
            <li key={version.id} className="bg-surface-raised rounded-xl">
              <button
                type="button"
                aria-expanded={expanded}
                onClick={() => {
                  setOpen(expanded ? null : version.id);
                }}
                className="flex min-h-11 w-full flex-col px-3 py-2 text-left"
              >
                <span className="text-content-muted text-xs tabular-nums">
                  {when.format(version.createdAt)}
                </span>
                <span className="truncate text-sm font-medium">
                  {version.title === "" ? t("common.untitled") : version.title}
                </span>
                <span
                  className={`text-content-muted text-sm break-words whitespace-pre-line ${
                    expanded ? "" : "line-clamp-2"
                  }`}
                >
                  {version.contentText}
                </span>
              </button>
              {expanded && (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    onRestore(version.id);
                  }}
                  className="text-accent flex min-h-11 items-center gap-2 px-3 pb-2 text-sm font-semibold disabled:opacity-40"
                >
                  <RotateCcw className="size-4" />
                  {t("versions.restore")}
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
