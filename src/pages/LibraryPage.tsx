import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarDays, Mic, Plus, Repeat, Search, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import {
  deleteSavedSearch,
  habitsProgress,
  listSavedSearches,
  openDailyNote,
} from "@/features/library/api";

import {
  archiveNote,
  createNote,
  listNotes,
  purgeExpiredTrash,
  purgeNote,
  restoreNote,
  trashNote,
  unarchiveNote,
  updateNote,
  type ListNotesRequest,
  TRASH_RETENTION_MS,
  type NoteScope,
  type NoteSummary,
} from "@/features/notes/api";
import { prefetchNote } from "@/features/notes/noteCache";
import { NoteCard, type NoteCardActions } from "@/features/notes/ui/NoteCard";
import { listTags } from "@/features/organisation/api";
import { presetClass, tagPaint } from "@/features/organisation/presetTags";
import type { QuickNote } from "@/features/quick-notes/api";
import { QuickNoteResult } from "@/features/quick-notes/ui/QuickNoteResult";
import { VoiceCapture } from "@/features/quick-notes/ui/VoiceCapture";
import { listNotesWithReminders } from "@/features/reminders/api";
import { describeError } from "@/shared/api/errors";
import { useLanguage, useT, type StringKey } from "@/shared/i18n";
import { useAppName } from "@/shared/lib/useAppName";
import { updateWidget } from "@/shared/platform/launch";
import type { NoteId } from "@/shared/types/ids";
import { ACTION_BUTTON_FLOATING, ACTION_BUTTON_SECONDARY } from "@/shared/ui/actionButton";

const TABS = [
  { scope: "active", labelKey: "library.tabActive" },
  { scope: "archived", labelKey: "library.tabArchived" },
  { scope: "trash", labelKey: "library.tabTrash" },
] as const satisfies readonly { scope: NoteScope; labelKey: StringKey }[];

/**
 * Ways of narrowing the list that are not a tag. Each is one question the core
 * already knows how to answer, so the filtering happens there, over every note,
 * rather than over the hundred the screen happens to hold.
 */
const SMART_FILTERS = [
  { id: "pinned", labelKey: "smart.pinned" },
  { id: "reminders", labelKey: "smart.reminders" },
  { id: "untagged", labelKey: "smart.untagged" },
  { id: "week", labelKey: "smart.week" },
  { id: "daily", labelKey: "smart.daily" },
  { id: "habits", labelKey: "smart.habits" },
] as const satisfies readonly { id: string; labelKey: StringKey }[];

type SmartFilter = (typeof SMART_FILTERS)[number]["id"];

/** One tag, or one smart filter, or neither — never both at once. */
type Filter = { readonly kind: "tag"; readonly id: string } | { readonly kind: "smart"; readonly id: SmartFilter } | null;

const WEEK_MS = 7 * 24 * 60 * 60 * 1000;

function requestFor(filter: Filter): Partial<ListNotesRequest> {
  if (filter === null) {
    return {};
  }
  if (filter.kind === "tag") {
    return { tagId: filter.id };
  }
  switch (filter.id) {
    case "pinned":
      return { pinnedOnly: true };
    case "reminders":
      return { hasReminder: true };
    case "untagged":
      return { untagged: true };
    case "week":
      return { updatedAfter: Date.now() - WEEK_MS };
    case "daily":
      return { noteType: "daily_note", sort: "created_desc" };
    case "habits":
      return { noteType: "habit" };
  }
}

/** How long the «Удалено · Отменить» line stays. */
const UNDO_MS = 5_000;

/** How often the trash re-reads the clock while it is on screen. */
const TRASH_TICK_MS = 20_000;

/**
 * One column of the masonry.
 *
 * Cards are dealt out one to each column in turn rather than measured: their
 * heights are not known until they are drawn, and dealing keeps the reading
 * order left to right, which is how a list of notes is read. The two columns end
 * up within a card's height of one another, which is what masonry is for.
 */
function columnOf(notes: readonly NoteSummary[], index: 0 | 1): readonly NoteSummary[] {
  return notes.filter((_, position) => position % 2 === index);
}

export function LibraryPage({
  onOpen,
  onSearch,
  dictateOnOpen = false,
}: {
  readonly onOpen: (id: NoteId) => void;
  /** Opens the search screen with a saved search already typed in. */
  readonly onSearch: (text: string) => void;
  /** True when the launcher shortcut asked for dictation rather than the list. */
  readonly dictateOnOpen?: boolean;
}): React.JSX.Element {
  const client = useQueryClient();
  const t = useT();
  const [scope, setScope] = useState<NoteScope>("active");

  // Dictation has two pieces of screen: the sheet while it listens, and the
  // line afterwards saying what was made. The line stays until it is dismissed
  // or another note is dictated — someone who looked away deserves to find out
  // what the app heard.
  const [dictating, setDictating] = useState(dictateOnOpen);
  const [dictated, setDictated] = useState<QuickNote | null>(null);

  // One filter at a time: narrowing by several at once would mostly produce
  // empty screens people cannot explain to themselves.
  const [filter, setFilter] = useState<Filter>(null);
  const tags = useQuery({ queryKey: ["tags"], queryFn: listTags });
  const saved = useQuery({ queryKey: ["saved-searches"], queryFn: listSavedSearches });
  const [appName] = useAppName();
  const [language] = useLanguage();

  // The key for «no filter» stays `""`: it is the list remembered between
  // launches (see `queryPersistence.ts`).
  const filterKey = filter === null ? "" : `${filter.kind}:${filter.id}`;
  const notes = useQuery({
    queryKey: ["notes", scope, filterKey],
    queryFn: () => listNotes({ scope, limit: 100, ...requestFor(filter) }),
  });

  const tagColors = new Map((tags.data ?? []).map((tag) => [tag.name, tag.color] as const));

  // Streaks for the habits on screen, in one read.
  const habitIds = (notes.data?.items ?? [])
    .filter((note) => note.noteType === "habit")
    .map((note) => note.id);
  const habits = useQuery({
    queryKey: ["habits", habitIds],
    queryFn: () => habitsProgress(habitIds, new Date()),
    enabled: habitIds.length > 0,
  });

  // Every note's soonest firing, in one call rather than one per card. The
  // reminders screen already answers exactly this question, so the library asks
  // it the same way and reads only the first reminder of each note. Nothing in
  // the trash asks for anything, so there it is not asked at all.
  const due = useQuery({
    queryKey: ["notes", "with-reminders"],
    queryFn: () => listNotesWithReminders(),
    enabled: scope !== "trash",
  });

  const nextReminder = new Map<NoteId, number>(
    (due.data?.items ?? []).flatMap((entry) => {
      const soonest = entry.reminders[0];
      return soonest === undefined ? [] : [[entry.note.id, soonest.scheduledAt] as const];
    }),
  );

  // The badge has to be right even while the active tab is showing, so the
  // count is its own query rather than a read off `notes.data.total`. `limit: 1`
  // keeps it cheap: only the total is used.
  const archivedCount = useQuery({
    queryKey: ["notes", "archived", "count"],
    queryFn: async () => (await listNotes({ scope: "archived", limit: 1 })).total,
  });

  const refresh = (): void => {
    void client.invalidateQueries({ queryKey: ["notes"] });
    void client.invalidateQueries({ queryKey: ["app-info"] });
  };

  // The trash counts down, so while it is on screen the clock is read again
  // every so often: that is what moves "осталось 12 мин" along and what drops a
  // note off the screen the moment its hour is up. Nothing ticks on the other
  // two tabs, where no rendered value depends on the time.
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (scope !== "trash") {
      return undefined;
    }

    setNow(Date.now());
    // Swept on arrival as well: the sweep is what actually erases, and the
    // screen about to be drawn should not be the one place still showing notes
    // the core no longer keeps.
    void purgeExpiredTrash().then(
      (removed) => {
        if (removed > 0) {
          refresh();
        }
      },
      () => {
        // A sweep that did not run leaves the trash a little fuller than it
        // should be, which is not worth an error on the screen.
      },
    );

    const timer = window.setInterval(() => {
      setNow(Date.now());
    }, TRASH_TICK_MS);
    return () => {
      window.clearInterval(timer);
    };
  }, [scope]);

  // The home-screen widget shows the top of this list — pinned first, then the
  // latest — so it is redrawn whenever the unfiltered list arrives.
  useEffect(() => {
    if (scope !== "active" || filter !== null || notes.data === undefined) {
      return;
    }
    void updateWidget({
      title: appName,
      empty: t("library.empty"),
      items: notes.data.items.slice(0, 4).map((note) => ({
        id: note.id,
        title: note.title === "" ? t("common.untitled") : note.title,
        pinned: note.isPinned,
      })),
    }).catch(() => {
      // Off-device, or no widget placed: nothing to redraw.
    });
  }, [scope, filter, notes.data, appName, t]);

  const today = useMutation({
    mutationFn: () =>
      openDailyNote(
        new Date(),
        new Date().toLocaleDateString(language, { day: "numeric", month: "long", year: "numeric" }),
      ),
    onSuccess: (note) => {
      client.setQueryData(["note", note.id], note);
      refresh();
      onOpen(note.id);
    },
  });

  const addHabit = useMutation({
    mutationFn: () => createNote({ noteType: "habit", title: t("habit.newTitle") }),
    onSuccess: (note) => {
      client.setQueryData(["note", note.id], note);
      refresh();
      onOpen(note.id);
    },
  });

  const forgetSearch = useMutation({
    mutationFn: deleteSavedSearch,
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: ["saved-searches"] });
    },
  });

  const pin = useMutation({
    mutationFn: (note: NoteSummary) => updateNote(note.id, { isPinned: !note.isPinned }),
    onSuccess: (note) => {
      client.setQueryData(["note", note.id], note);
      refresh();
    },
  });

  // The note that was just thrown out, for the line that offers it back.
  const [undo, setUndo] = useState<{ readonly id: NoteId; readonly title: string } | null>(null);
  const undoTimer = useRef<number | null>(null);
  useEffect(
    () => () => {
      if (undoTimer.current !== null) {
        window.clearTimeout(undoTimer.current);
      }
    },
    [],
  );

  const add = useMutation({
    mutationFn: () => createNote({}),
    onSuccess: (note) => {
      // The editor is about to ask for exactly this note; it already has it.
      client.setQueryData(["note", note.id], note);
      refresh();
      onOpen(note.id);
    },
  });

  // One mutation per row would remount on every list refetch, so the row id is
  // carried in the variables and used to grey out just that card.
  const archive = useMutation({
    mutationFn: (input: { readonly id: NoteId; readonly archived: boolean }) =>
      input.archived ? unarchiveNote(input.id) : archiveNote(input.id),
    onSuccess: refresh,
  });

  const restore = useMutation({
    mutationFn: (id: NoteId) => restoreNote(id),
    onSuccess: refresh,
  });

  const remove = useMutation({
    mutationFn: (note: NoteSummary) => trashNote(note.id),
    onSuccess: (_, note) => {
      refresh();
      if (undoTimer.current !== null) {
        window.clearTimeout(undoTimer.current);
      }
      setUndo({ id: note.id, title: note.title === "" ? t("common.untitled") : note.title });
      undoTimer.current = window.setTimeout(() => {
        setUndo(null);
      }, UNDO_MS);
    },
  });

  const purge = useMutation({
    mutationFn: (id: NoteId) => purgeNote(id),
    onSuccess: refresh,
  });

  let busyId: NoteId | null = null;
  if (archive.isPending) {
    busyId = archive.variables.id;
  } else if (remove.isPending) {
    busyId = remove.variables.id;
  } else if (pin.isPending) {
    busyId = pin.variables.id;
  } else if (restore.isPending) {
    busyId = restore.variables;
  } else if (purge.isPending) {
    busyId = purge.variables;
  }

  // A note whose hour is up is gone whether or not the sweep has run yet, so it
  // leaves the screen on the tick rather than on the next refetch.
  const listed = (notes.data?.items ?? []).filter(
    (note) =>
      scope !== "trash" || (note.deletedAt !== null && now - note.deletedAt < TRASH_RETENTION_MS),
  );

  const actionsFor = (note: NoteSummary): NoteCardActions => {
    if (scope === "trash") {
      const left = TRASH_RETENTION_MS - (now - (note.deletedAt ?? now));
      return {
        kind: "trash",
        minutesLeft: Math.floor(left / 60_000),
        onRestore: () => {
          restore.mutate(note.id);
        },
        onPurge: () => {
          purge.mutate(note.id);
        },
      };
    }

    return {
      kind: "library",
      onArchive: () => {
        archive.mutate({ id: note.id, archived: note.isArchived });
      },
      onDelete: () => {
        remove.mutate(note);
      },
      onPin: () => {
        pin.mutate(note);
      },
    };
  };

  const renderCard = (note: NoteSummary): React.JSX.Element => (
    <NoteCard
      key={note.id}
      note={note}
      busy={busyId === note.id}
      actions={actionsFor(note)}
      reminderAt={nextReminder.get(note.id) ?? null}
      tagColors={tagColors}
      streak={
        note.noteType === "habit"
          ? {
              days: habits.data?.[note.id]?.streak ?? 0,
              doneToday: habits.data?.[note.id]?.doneToday ?? false,
            }
          : null
      }
      onIntent={() => {
        prefetchNote(client, note.id);
      }}
      onOpen={() => {
        onOpen(note.id);
      }}
    />
  );

  let emptyKey: StringKey = "library.empty";
  if (scope === "archived") {
    emptyKey = "library.archiveEmpty";
  } else if (scope === "trash") {
    emptyKey = "library.trashEmpty";
  }

  const failure =
    archive.error ??
    remove.error ??
    restore.error ??
    purge.error ??
    pin.error ??
    today.error ??
    addHabit.error ??
    add.error;

  return (
    <div className="flex flex-col gap-4">
      {/* What these used to be: buttons floating over the bottom of the list.
          They sat on top of the notes and moved with nothing, so they are a row
          now, on the line the search field used to occupy. Creating is no longer
          among them — it is the one action worth a thumb of its own. */}
      <div className="flex items-center justify-end gap-2">
        {/* The day's note: one tap to the page for today, made on first use. */}
        <button
          type="button"
          aria-label={t("library.today")}
          disabled={today.isPending}
          onClick={() => {
            today.mutate();
          }}
          className={`${ACTION_BUTTON_SECONDARY} disabled:opacity-40`}
        >
          <CalendarDays className="size-5" />
        </button>

        <button
          type="button"
          aria-label={t("library.newHabit")}
          disabled={addHabit.isPending}
          onClick={() => {
            addHabit.mutate();
          }}
          className={`${ACTION_BUTTON_SECONDARY} disabled:opacity-40`}
        >
          <Repeat className="size-5" />
        </button>

        {/* Dictation is the faster way in, not the only one: a phone in a quiet
            room is a phone that needs the keyboard. */}
        <button
          type="button"
          aria-label={t("quick.dictate")}
          onClick={() => {
            setDictating(true);
          }}
          className={ACTION_BUTTON_SECONDARY}
        >
          <Mic className="size-5" />
        </button>
      </div>

      {/* Directly under the buttons, before the list: a confirmation rendered
          after a hundred cards is a confirmation nobody ever sees. */}
      {dictated !== null && (
        <QuickNoteResult
          dictated={dictated}
          onOpen={onOpen}
          onChanged={refresh}
          onDismiss={() => {
            setDictated(null);
          }}
        />
      )}

      {dictating && (
        <VoiceCapture
          onCreated={(note) => {
            setDictating(false);
            setDictated(note);
            refresh();
          }}
          onClose={() => {
            setDictating(false);
          }}
        />
      )}

      {/* The filters: the questions the library always knows how to answer,
          the searches someone kept, then their tags. One row, scrolled
          sideways, so the list itself stays where the thumb expects it. */}
      <div className="-mx-4 flex gap-2 overflow-x-auto px-4 pb-1">
        <button
          type="button"
          aria-pressed={filter === null}
          onClick={() => {
            setFilter(null);
          }}
          className={`min-h-11 shrink-0 rounded-xl px-3 text-sm ${
            filter === null ? "bg-accent text-accent-content" : "bg-surface-raised text-content-muted"
          }`}
        >
          {t("filing.all")}
        </button>
        {SMART_FILTERS.map((smart) => {
          const chosen = filter?.kind === "smart" && filter.id === smart.id;
          return (
            <button
              key={smart.id}
              type="button"
              aria-pressed={chosen}
              onClick={() => {
                setFilter(chosen ? null : { kind: "smart", id: smart.id });
              }}
              className={`min-h-11 shrink-0 rounded-xl px-3 text-sm ${
                chosen ? "bg-accent text-accent-content" : "bg-surface-raised text-content-muted"
              }`}
            >
              {t(smart.labelKey)}
            </button>
          );
        })}
        {(saved.data ?? []).map((search) => (
          <span
            key={search.id}
            className="bg-surface-raised text-content-muted flex min-h-11 shrink-0 items-center rounded-xl text-sm"
          >
            <button
              type="button"
              aria-label={t("saved.run", { name: search.name })}
              onClick={() => {
                onSearch(search.text);
              }}
              className="flex min-h-11 items-center gap-1.5 pl-3"
            >
              <Search className="size-3.5" />
              {search.name}
            </button>
            <button
              type="button"
              aria-label={t("saved.delete", { name: search.name })}
              disabled={forgetSearch.isPending}
              onClick={() => {
                forgetSearch.mutate(search.id);
              }}
              className="flex size-11 items-center justify-center opacity-60 disabled:opacity-30"
            >
              <X className="size-3.5" />
            </button>
          </span>
        ))}
        {(tags.data ?? []).map((tag) => {
          const chosen = filter?.kind === "tag" && filter.id === tag.id;
          const paint = tagPaint(tag.name, tag.color);
          return (
            <button
              key={tag.id}
              type="button"
              aria-pressed={chosen}
              onClick={() => {
                setFilter(chosen ? null : { kind: "tag", id: tag.id });
              }}
              className={`min-h-11 shrink-0 rounded-xl px-3 text-sm ${
                paint !== null
                  ? `${presetClass(paint)} font-semibold ${chosen ? "tag-mesh-chosen" : ""}`
                  : chosen
                    ? "bg-accent text-accent-content"
                    : "bg-surface-raised text-content-muted"
              }`}
            >
              {paint === null ? `#${tag.name}` : tag.name}
            </button>
          );
        })}
      </div>

      <div role="tablist" className="bg-surface-sunken flex gap-1 rounded-2xl p-1">
        {TABS.map((tab) => {
          const selected = scope === tab.scope;
          const count = tab.scope === "archived" ? (archivedCount.data ?? 0) : 0;
          // The trash is an icon and no word: it is the tab nobody goes looking
          // for, and the two that are named are the ones people came for.
          const isTrash = tab.scope === "trash";
          return (
            <button
              key={tab.scope}
              type="button"
              role="tab"
              aria-selected={selected}
              aria-label={isTrash ? t(tab.labelKey) : undefined}
              onClick={() => {
                setScope(tab.scope);
              }}
              className={`flex min-h-11 items-center justify-center gap-1.5 rounded-xl text-sm font-medium transition-colors ${
                isTrash ? "w-14 shrink-0" : "flex-1"
              } ${selected ? "bg-accent text-accent-content" : "text-content-muted"}`}
            >
              {isTrash ? <Trash2 className="size-5" /> : t(tab.labelKey)}
              {count > 0 && (
                <span
                  className={`rounded-full px-1.5 py-0.5 text-xs tabular-nums ${
                    selected ? "bg-accent-content/15" : "bg-surface-raised text-content-muted"
                  }`}
                >
                  {count}
                </span>
              )}
            </button>
          );
        })}
      </div>

      {/* Said once, at the top of the trash: the hour is the whole contract of
          this tab, and a card counting down only explains itself afterwards. */}
      {scope === "trash" && listed.length > 0 && (
        <p className="text-content-muted text-xs">{t("library.trashHint")}</p>
      )}

      {/* The list clears the floating button by its height plus a card's worth
          of air, so the last note is never the one hiding under it. */}
      <section className="pb-28">
        {notes.isPending && <p className="text-content-muted text-sm">{t("common.loading")}</p>}
        {notes.error !== null && (
          <p className="text-danger text-sm">{describeError(notes.error, t)}</p>
        )}
        {notes.data !== undefined && listed.length === 0 && (
          <p className="text-content-muted text-sm">{t(emptyKey)}</p>
        )}

        {/* Two columns of cards rather than one column of strips: a note is a
            piece of paper, and half the width is enough for one to say what it
            is. Each column is its own list so that a card can be as tall as it
            needs to be without the one beside it stretching to match. */}
        <div className="flex items-start gap-3">
          <ul className="flex min-w-0 flex-1 flex-col gap-3">
            {columnOf(listed, 0).map(renderCard)}
          </ul>
          <ul className="flex min-w-0 flex-1 flex-col gap-3">
            {columnOf(listed, 1).map(renderCard)}
          </ul>
        </div>
      </section>

      {failure !== null && <p className="text-danger text-sm">{describeError(failure, t)}</p>}

      {/* Thrown out by a swipe that may not have been meant: the note is in
          the trash either way, and this puts it back without going there. */}
      {undo !== null && (
        <div
          role="status"
          className="bg-content text-surface fixed bottom-[calc(1.5rem+env(safe-area-inset-bottom))] left-4 z-30 flex max-w-[calc(100%-7.5rem)] items-center gap-3 rounded-2xl py-2 pr-2 pl-4 shadow-lg"
        >
          <span className="min-w-0 truncate text-sm">{t("undo.deleted", { title: undo.title })}</span>
          <button
            type="button"
            onClick={() => {
              restore.mutate(undo.id);
              setUndo(null);
            }}
            className="text-accent min-h-11 shrink-0 rounded-xl px-3 text-sm font-semibold"
          >
            {t("undo.action")}
          </button>
        </div>
      )}

      {/* The one thing this screen is for, in the corner a thumb already rests
          in. Fixed to the window rather than to the list: it is as reachable at
          the top of a hundred notes as at the bottom of them. */}
      <button
        type="button"
        aria-label={t("library.newNote")}
        onClick={() => {
          add.mutate();
        }}
        disabled={add.isPending}
        className={`${ACTION_BUTTON_FLOATING} disabled:opacity-40`}
      >
        <Plus className="size-7" />
      </button>
    </div>
  );
}
