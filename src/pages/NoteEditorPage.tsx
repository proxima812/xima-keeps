import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AlarmClock,
  ArrowLeft,
  History,
  ListChecks,
  Lock,
  LockOpen,
  MoreVertical,
  Palette,
  Paperclip,
  Pin,
  PinOff,
  Tags,
} from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import { isImage, type Attachment } from "@/features/attachments/api";
import {
  AttachmentGallery,
  AttachPanel,
  NoteCover,
} from "@/features/attachments/ui/NoteAttachments";
import { restoreVersion } from "@/features/library/api";
import { Backlinks } from "@/features/library/ui/Backlinks";
import { HabitTracker } from "@/features/library/ui/HabitTracker";
import { isUnlocked, LockGate, markUnlocked } from "@/features/library/ui/LockGate";
import { VersionsPanel } from "@/features/library/ui/VersionsPanel";
import { getNote, updateNote, type Note, type UpdateNoteRequest } from "@/features/notes/api";
import { authenticate } from "@/shared/platform/launch";
import { noteKey, writeDraft, writeSaved } from "@/features/notes/noteCache";
import { RichTextEditor, type EditorSnapshot } from "@/features/notes/editor/RichTextEditor";
import { GradientPicker } from "@/features/notes/ui/GradientPicker";
import {
  deleteReminder,
  listRemindersForNote,
  listReminderSounds,
  listReminderTimePresets,
  saveReminderTimePresets,
  upsertReminderForNote,
} from "@/features/reminders/api";
import { NoteFiling } from "@/features/organisation/ui/NoteFiling";
import { NoteChecklist } from "@/features/tasks/ui/NoteChecklist";
import { ReminderPanel } from "@/features/reminders/ui/ReminderPanel";
import type { Reminder } from "@/features/reminders/api";
import { describeError } from "@/shared/api/errors";
import { useT } from "@/shared/i18n";
import { findGradient } from "@/shared/lib/gradients";
import { useBackGuard } from "@/shared/lib/useBackGuard";
import { deviceTimeZone, type NoteId } from "@/shared/types/ids";

/** Idle time before an edit is persisted. Long enough to coalesce typing. */
const AUTOSAVE_DELAY_MS = 600;

interface NoteEditorPageProps {
  readonly id: NoteId;
  readonly onBack: () => void;
  /** Following a link to another note. */
  readonly onOpenNote: (id: NoteId) => void;
}

/** How long a restore waits for saves already on their way, at most. */
const SAVE_WAIT_MS = 3_000;

export function NoteEditorPage({ id, onBack, onOpenNote }: NoteEditorPageProps): React.JSX.Element {
  const client = useQueryClient();
  const t = useT();
  const note = useQuery({ queryKey: noteKey(id), queryFn: () => getNote(id) });

  const save = useMutation({
    mutationKey: ["note-save", id],
    mutationFn: (patch: UpdateNoteRequest) => updateNote(id, patch),
    // On the mutation rather than on `mutate`, so it still runs when the save
    // finishes after the screen has been left — which is the usual case for
    // the last one.
    onSuccess: (saved) => {
      writeSaved(client, saved);
    },
    onError: () => {
      // The cache holds text the core never took; let the next open ask.
      void client.invalidateQueries({ queryKey: noteKey(id) });
    },
  });

  // The pending patch lives in a ref so that typing does not re-render the
  // screen on every keystroke; only the timer reads it.
  const pending = useRef<UpdateNoteRequest>({});
  const timer = useRef<number | null>(null);
  const { mutate } = save;

  const flush = useCallback((): void => {
    if (timer.current !== null) {
      clearTimeout(timer.current);
      timer.current = null;
    }
    if (Object.keys(pending.current).length === 0) {
      return;
    }
    const patch = pending.current;
    pending.current = {};
    // Into the cache first, then to the core: reopening the note a moment
    // later has to show this text even if the save has not answered yet.
    writeDraft(client, id, patch);
    mutate(patch);
  }, [client, id, mutate]);

  /** Whether anything was typed since the editor was seeded. */
  const touched = useRef(false);

  const schedule = useCallback(
    (patch: UpdateNoteRequest): void => {
      touched.current = true;
      pending.current = { ...pending.current, ...patch };
      if (timer.current !== null) {
        clearTimeout(timer.current);
      }
      timer.current = window.setTimeout(flush, AUTOSAVE_DELAY_MS);
    },
    [flush],
  );

  // Leaving the screen must not lose the last few hundred milliseconds of
  // typing, so the unmount flushes whatever the timer has not written yet.
  useEffect(() => flush, [flush]);

  const leave = (): void => {
    flush();
    void client.invalidateQueries({ queryKey: ["notes"] });
    void client.invalidateQueries({ queryKey: ["app-info"] });
    onBack();
  };

  // The back gesture is how most people leave a screen on Android, so it has to
  // run the same exit as the arrow — flush included — not close the app.
  useBackGuard(true, leave);

  const follow = (target: NoteId): void => {
    flush();
    void client.invalidateQueries({ queryKey: ["notes"] });
    onOpenNote(target);
  };

  const [unlockedNow, setUnlockedNow] = useState(() => isUnlocked(id));

  // The note the editor was started from. A cached copy is drawn at once; if
  // the read that follows finds the core further along — a backup restored, a
  // save from another screen — and nothing has been typed yet, the editor is
  // started again from the newer copy instead of keeping the old one.
  const [seed, setSeed] = useState<Note | null>(null);
  let current = seed;
  if (
    note.data != null &&
    (seed === null || (!touched.current && note.data.revision > seed.revision))
  ) {
    current = note.data;
    setSeed(note.data);
  }

  /** Starts the editor again from a note the core just handed back. */
  const replace = (next: Note): void => {
    client.setQueryData(noteKey(id), next);
    touched.current = false;
    setSeed(next);
  };

  // Putting a version back has to land after every save already sent, or a
  // save still in flight would write the text being replaced over it again.
  const restore = useMutation({
    mutationFn: async (versionId: string) => {
      flush();
      const started = Date.now();
      while (
        client.isMutating({ mutationKey: ["note-save", id] }) > 0 &&
        Date.now() - started < SAVE_WAIT_MS
      ) {
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
      return restoreVersion(id, versionId);
    },
    onSuccess: async (next) => {
      replace(next);
      await client.invalidateQueries({ queryKey: ["versions", id] });
    },
  });

  if (current !== null && current.isLocked && !unlockedNow) {
    return (
      <LockGate
        noteId={id}
        title={current.title}
        onUnlocked={() => {
          setUnlockedNow(true);
        }}
        onBack={leave}
      />
    );
  }

  if (current === null) {
    if (note.isPending) {
      return <p className="text-content-muted p-4 text-sm">{t("common.loading")}</p>;
    }
    if (note.error !== null) {
      return <p className="text-danger p-4 text-sm">{describeError(note.error, t)}</p>;
    }
    return <p className="text-content-muted p-4 text-sm">{t("editor.notFound")}</p>;
  }

  return (
    <Loaded
      key={current.revision}
      note={current}
      onLeave={leave}
      onPatch={schedule}
      saving={save.isPending}
      onOpenNote={follow}
      onRestore={(versionId) => {
        restore.mutate(versionId);
      }}
      restoring={restore.isPending}
    />
  );
}

interface LoadedProps {
  readonly note: Note;
  readonly onLeave: () => void;
  readonly onPatch: (patch: UpdateNoteRequest) => void;
  readonly saving: boolean;
  readonly onOpenNote: (id: NoteId) => void;
  readonly onRestore: (versionId: string) => void;
  readonly restoring: boolean;
}

/**
 * The editor proper, mounted only once the note exists.
 *
 * Splitting it out is what lets the title and body start from server data
 * without the inputs being re-seeded on every refetch.
 */
function Loaded({
  note,
  onLeave,
  onPatch,
  saving,
  onOpenNote,
  onRestore,
  restoring,
}: LoadedProps): React.JSX.Element {
  const client = useQueryClient();
  const t = useT();
  const [title, setTitle] = useState(note.title);
  const [cover, setCover] = useState(note.background);
  // Read by an upload that finishes after several renders, which must see the
  // cover as it is then, not as it was when the upload started.
  const coverRef = useRef(note.background);
  const [viewing, setViewing] = useState<string | null>(null);
  const [showAttach, setShowAttach] = useState(false);
  const [currentContentText, setCurrentContentText] = useState(note.contentText);
  const [color, setColor] = useState(note.color);
  const [showColors, setShowColors] = useState(false);
  const [showReminder, setShowReminder] = useState(false);
  const [showFiling, setShowFiling] = useState(false);
  const [showChecklist, setShowChecklist] = useState(false);
  const [showMore, setShowMore] = useState(false);
  const [showVersions, setShowVersions] = useState(false);
  const [pinned, setPinned] = useState(note.isPinned);
  const [locked, setLocked] = useState(note.isLocked);
  const [lockNotice, setLockNotice] = useState<string | null>(null);

  // Locking asks for the device lock first: a note locked on a phone that
  // cannot be unlocked by its owner is a note they may never get back into.
  const toggleLock = (): void => {
    if (locked) {
      setLocked(false);
      setLockNotice(null);
      onPatch({ isLocked: false });
      return;
    }
    authenticate(t("lock.promptTitle"), title)
      .then((answer) => {
        if (!answer.ok) {
          return;
        }
        markUnlocked(note.id);
        setLocked(true);
        onPatch({ isLocked: true });
        setLockNotice(answer.available ? t("lock.done") : t("lock.noDeviceLock"));
      })
      .catch(() => {
        setLockNotice(t("lock.noDeviceLock"));
      });
  };

  const reminders = useQuery({
    queryKey: ["reminders", note.id],
    queryFn: () => listRemindersForNote(note.id),
  });
  /** The reminder being edited, or `null` while adding a new one. */
  const [editing, setEditing] = useState<Reminder | null>(null);
  const sounds = useQuery({
    queryKey: ["reminder-sounds"],
    queryFn: listReminderSounds,
  });
  const timePresets = useQuery({
    queryKey: ["reminder-time-presets"],
    queryFn: listReminderTimePresets,
  });
  const saveTimePresets = useMutation({
    mutationFn: saveReminderTimePresets,
    // The core is what sorts and deduplicates, so the answer it gives is the
    // list to show — writing the request into the cache would briefly display
    // an order the user is about to see change.
    onSuccess: (next) => {
      client.setQueryData(["reminder-time-presets"], next);
    },
  });
  const saveReminder = useMutation({
    mutationFn: upsertReminderForNote,
    onSuccess: async () => {
      setEditing(null);
      setShowReminder(false);
      await client.invalidateQueries({ queryKey: ["reminders", note.id] });
    },
  });
  const removeReminder = useMutation({
    mutationFn: deleteReminder,
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: ["reminders", note.id] });
    },
  });

  const gradient = findGradient(color);

  // The colour goes on the document rather than on this screen's own box. The
  // safe-area strips under the status bar and above the gesture bar are padding
  // on `#root`, so a background that starts inside them leaves a band of theme
  // colour at the top and bottom of a coloured note. Painting `<html>` fills the
  // whole window, insets included, with one gradient instead of two that meet.
  useEffect(() => {
    const root = document.documentElement;
    if (gradient === null) {
      return;
    }
    root.dataset["note"] = gradient.id;
    root.classList.add("note-surface");
    return () => {
      delete root.dataset["note"];
      root.classList.remove("note-surface");
    };
  }, [gradient]);

  // Registered after the screen's own guard, so back closes an open panel first
  // and only then leaves the note.
  useBackGuard(showReminder, () => {
    setShowReminder(false);
  });
  useBackGuard(showColors, () => {
    setShowColors(false);
  });
  useBackGuard(showFiling, () => {
    setShowFiling(false);
  });
  useBackGuard(showChecklist, () => {
    setShowChecklist(false);
  });
  useBackGuard(showAttach, () => {
    setShowAttach(false);
  });
  useBackGuard(showMore, () => {
    setShowMore(false);
  });
  useBackGuard(showVersions, () => {
    setShowVersions(false);
  });

  const changeCover = useCallback(
    (next: string | null): void => {
      coverRef.current = next;
      setCover(next);
      onPatch({ background: next });
    },
    [onPatch],
  );

  // The first photo a note gets becomes its cover, the way a link's page picks
  // its own og:image. Another can be chosen in the viewer; none is forced.
  const onAdded = useCallback(
    (attachment: Attachment): void => {
      if (coverRef.current === null && isImage(attachment) && attachment.hasThumbnail) {
        changeCover(attachment.id);
      }
    },
    [changeCover],
  );

  const titleField = useRef<HTMLTextAreaElement>(null);
  // Grows with the text up to three lines, then scrolls inside itself: a long
  // title is read in full without pushing the note off the screen.
  useLayoutEffect(() => {
    const field = titleField.current;
    if (field === null) {
      return;
    }
    field.style.height = "auto";
    field.style.height = `${String(field.scrollHeight)}px`;
  }, [title]);

  const onBody = useCallback(
    (snapshot: EditorSnapshot): void => {
      setCurrentContentText(snapshot.contentText);
      onPatch({ contentText: snapshot.contentText, contentJson: snapshot.contentJson });
    },
    [onPatch],
  );

  return (
    // The colour itself is on `<html>` (see the effect above); this box only
    // lays the screen out. The ink and the link colour arrive by inheritance.
    <div className="flex flex-1 flex-col">
      <header className="flex items-center gap-1 p-2">
        <button
          type="button"
          aria-label={t("common.back")}
          onClick={onLeave}
          className="text-content flex size-11 shrink-0 items-center justify-center rounded-full"
        >
          <ArrowLeft className="size-5" />
        </button>

        <span className="text-content-muted flex-1 text-center text-xs">
          {saving ? t("editor.saving") : t("editor.saved")}
        </span>

        <button
          type="button"
          aria-label={t("reminder.title")}
          aria-pressed={showReminder}
          onClick={() => {
            setShowReminder((open) => !open);
          }}
          className={`flex size-11 shrink-0 items-center justify-center rounded-full ${
            reminders.data === undefined || reminders.data.length === 0
              ? "text-content"
              : "text-accent"
          }`}
        >
          <AlarmClock className="size-5" />
        </button>

        <button
          type="button"
          aria-label={t("attach.title")}
          aria-pressed={showAttach}
          onClick={() => {
            setShowAttach((open) => !open);
          }}
          className="text-content flex size-11 shrink-0 items-center justify-center rounded-full"
        >
          <Paperclip className="size-5" />
        </button>

        <button
          type="button"
          aria-label={t("checklist.open")}
          aria-pressed={showChecklist}
          onClick={() => {
            setShowChecklist((open) => !open);
          }}
          className="text-content flex size-11 shrink-0 items-center justify-center rounded-full"
        >
          <ListChecks className="size-5" />
        </button>

        <button
          type="button"
          aria-label={t("filing.open")}
          aria-pressed={showFiling}
          onClick={() => {
            setShowFiling((open) => !open);
          }}
          className="text-content flex size-11 shrink-0 items-center justify-center rounded-full"
        >
          <Tags className="size-5" />
        </button>

        <button
          type="button"
          aria-label={t("editor.color")}
          aria-pressed={showColors}
          onClick={() => {
            setShowColors((open) => !open);
          }}
          className="text-content flex size-11 shrink-0 items-center justify-center rounded-full"
        >
          <Palette className="size-5" />
        </button>

        <button
          type="button"
          aria-label={t("editor.more")}
          aria-pressed={showMore}
          onClick={() => {
            setShowMore((open) => !open);
          }}
          className="text-content flex size-9 shrink-0 items-center justify-center rounded-full"
        >
          <MoreVertical className="size-5" />
        </button>
      </header>

      {showMore && (
        <div className="px-4 pb-2">
          <div data-panel="" className="bg-surface-sunken flex flex-col gap-1 rounded-2xl p-2">
            <button
              type="button"
              aria-pressed={pinned}
              onClick={() => {
                setPinned(!pinned);
                onPatch({ isPinned: !pinned });
              }}
              className="flex min-h-11 items-center gap-3 rounded-xl px-3 text-left text-sm"
            >
              {pinned ? <PinOff className="size-4" /> : <Pin className="size-4" />}
              {pinned ? t("card.unpin") : t("card.pin")}
            </button>
            <button
              type="button"
              aria-pressed={locked}
              onClick={toggleLock}
              className="flex min-h-11 items-center gap-3 rounded-xl px-3 text-left text-sm"
            >
              {locked ? <LockOpen className="size-4" /> : <Lock className="size-4" />}
              {locked ? t("lock.remove") : t("lock.add")}
            </button>
            <button
              type="button"
              aria-pressed={showVersions}
              onClick={() => {
                setShowVersions((open) => !open);
              }}
              className="flex min-h-11 items-center gap-3 rounded-xl px-3 text-left text-sm"
            >
              <History className="size-4" />
              {t("versions.title")}
            </button>
            {lockNotice !== null && (
              <p className="text-content-muted px-3 pb-1 text-xs">{lockNotice}</p>
            )}
          </div>
        </div>
      )}

      {showVersions && (
        <div className="px-4 pb-2">
          <VersionsPanel noteId={note.id} busy={restoring || saving} onRestore={onRestore} />
        </div>
      )}

      {showReminder && (
        <div className="px-4 pb-2">
          {reminders.isPending || sounds.isPending || timePresets.isPending ? (
            <p className="text-content-muted py-3 text-sm">{t("reminder.loading")}</p>
          ) : reminders.error !== null || sounds.error !== null || timePresets.error !== null ? (
            <p className="text-danger py-3 text-sm">
              {describeError(reminders.error ?? sounds.error ?? timePresets.error, t)}
            </p>
          ) : reminders.data !== undefined &&
            sounds.data !== undefined &&
            timePresets.data !== undefined ? (
            <ReminderPanel
              initial={editing}
              existing={reminders.data}
              onEdit={setEditing}
              onRemove={(id) => {
                removeReminder.mutate(id);
              }}
              sounds={sounds.data}
              noteTitle={title}
              presets={timePresets.data}
              onSavePresets={(next) => {
                saveTimePresets.mutate(next);
              }}
              busy={saveReminder.isPending || removeReminder.isPending}
              error={
                saveReminder.error !== null
                  ? describeError(saveReminder.error, t)
                  : removeReminder.error !== null
                    ? describeError(removeReminder.error, t)
                    : null
              }
              onSave={(value) => {
                saveReminder.mutate({
                  reminderId: editing?.id ?? null,
                  noteId: note.id,
                  title: value.title,
                  body: currentContentText,
                  scheduledAt: value.scheduledAt,
                  timezone: deviceTimeZone(),
                  sound: value.sound,
                  recurrence: value.recurrence,
                });
              }}
              onClose={() => {
                setEditing(null);
                setShowReminder(false);
              }}
            />
          ) : null}
        </div>
      )}

      {showAttach && (
        <div className="px-4 pb-2">
          <AttachPanel noteId={note.id} onAdded={onAdded} />
        </div>
      )}

      {showChecklist && (
        <div className="px-4 pb-2">
          <NoteChecklist noteId={note.id} />
        </div>
      )}

      {showFiling && (
        <div className="px-4 pb-2">
          <NoteFiling noteId={note.id} />
        </div>
      )}

      {showColors && (
        <div className="px-4 pb-2">
          <GradientPicker
            value={color}
            onChange={(next) => {
              setColor(next);
              onPatch({ color: next });
            }}
          />
        </div>
      )}

      <div className="flex flex-1 flex-col gap-2 px-4 pb-2">
        {cover !== null && (
          <NoteCover
            id={cover}
            onOpen={() => {
              setViewing(cover);
            }}
          />
        )}

        {/* A title is one line of meaning, so Enter does not break it and a
            pasted newline becomes a space — but it wraps, up to three lines. */}
        <textarea
          ref={titleField}
          rows={1}
          value={title}
          onChange={(event) => {
            const next = event.target.value.replace(/\s*\n+\s*/g, " ");
            setTitle(next);
            onPatch({ title: next });
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
            }
          }}
          placeholder={t("editor.titlePlaceholder")}
          aria-label={t("editor.titlePlaceholder")}
          className="max-h-[calc(3lh+1rem)] min-h-12 w-full resize-none overflow-y-auto bg-transparent py-2 text-2xl leading-tight font-semibold tracking-tight break-words outline-none"
        />

        {note.noteType === "habit" && <HabitTracker noteId={note.id} />}

        <RichTextEditor
          initialJson={note.contentJson}
          initialText={note.contentText}
          onChange={onBody}
          noteId={note.id}
          onOpenNote={onOpenNote}
        />

        <AttachmentGallery
          noteId={note.id}
          cover={cover}
          onCover={changeCover}
          viewing={viewing}
          onView={setViewing}
        />

        <Backlinks noteId={note.id} onOpen={onOpenNote} />
      </div>
    </div>
  );
}
