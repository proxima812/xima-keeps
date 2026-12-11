import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Download, FileText, ImageIcon, ImageOff, Paperclip, Trash2, X } from "lucide-react";
import { useRef, useState } from "react";

import { describeError } from "@/shared/api/errors";
import { useLanguage, useT } from "@/shared/i18n";
import { useBackGuard } from "@/shared/lib/useBackGuard";
import type { NoteId } from "@/shared/types/ids";

import {
  addAttachment,
  deleteAttachment,
  exportAttachment,
  formatSize,
  isImage,
  listAttachments,
  type Attachment,
} from "../api";
import { useAttachmentImage } from "../useAttachmentImage";

function attachmentsKey(noteId: NoteId): readonly ["attachments", NoteId] {
  return ["attachments", noteId];
}

/** A photo the WebView could decode, so there is something to show for it. */
function isShowable(attachment: Attachment): boolean {
  return isImage(attachment) && attachment.hasThumbnail;
}

export function useNoteAttachments(noteId: NoteId) {
  return useQuery({
    queryKey: attachmentsKey(noteId),
    queryFn: () => listAttachments(noteId),
  });
}

/**
 * The two ways in: a photo from the gallery, or any file at all.
 *
 * Both are plain `<input type="file">`: the WebView hands them to the system
 * picker, which is the picker people already know, with their cloud drives in
 * it. Several can be picked at once and are stored one after another.
 */
export function AttachPanel({
  noteId,
  onAdded,
}: {
  readonly noteId: NoteId;
  readonly onAdded: (attachment: Attachment) => void;
}): React.JSX.Element {
  const t = useT();
  const client = useQueryClient();
  const photos = useRef<HTMLInputElement>(null);
  const files = useRef<HTMLInputElement>(null);

  const add = useMutation({
    mutationFn: async (picked: readonly File[]) => {
      const added: Attachment[] = [];
      for (const file of picked) {
        const attachment = await addAttachment(noteId, file);
        added.push(attachment);
        onAdded(attachment);
      }
      return added;
    },
    onSettled: async () => {
      await client.invalidateQueries({ queryKey: attachmentsKey(noteId) });
    },
  });

  const pick = (event: React.ChangeEvent<HTMLInputElement>): void => {
    const picked = Array.from(event.target.files ?? []);
    // Cleared so that picking the same file again still counts as a change.
    event.target.value = "";
    if (picked.length > 0) {
      add.mutate(picked);
    }
  };

  let error: string | null = null;
  if (add.error instanceof RangeError) {
    error = t("attach.tooLarge", { name: add.error.message });
  } else if (add.error !== null) {
    error = describeError(add.error, t);
  }

  const button =
    "bg-surface-raised text-content flex min-h-11 flex-1 items-center justify-center gap-2 rounded-xl px-3 text-sm font-medium disabled:opacity-40";

  return (
    <section
      aria-label={t("attach.title")}
      data-panel=""
      className="bg-surface-sunken flex flex-col gap-2 rounded-2xl p-4"
    >
      <h3 className="text-content-muted text-sm font-medium">{t("attach.title")}</h3>
      <div className="flex gap-2">
        <button
          type="button"
          disabled={add.isPending}
          onClick={() => photos.current?.click()}
          className={button}
        >
          <ImageIcon className="size-4" />
          {t("attach.photo")}
        </button>
        <button
          type="button"
          disabled={add.isPending}
          onClick={() => files.current?.click()}
          className={button}
        >
          <Paperclip className="size-4" />
          {t("attach.file")}
        </button>
      </div>
      <input ref={photos} type="file" accept="image/*" multiple hidden onChange={pick} />
      <input ref={files} type="file" multiple hidden onChange={pick} />
      {add.isPending && <p className="text-content-muted text-sm">{t("attach.uploading")}</p>}
      {error !== null && (
        <p role="alert" className="text-danger text-sm">
          {error}
        </p>
      )}
    </section>
  );
}

/** A thumbnail tile; the original is only read once the photo is opened. */
function Thumb({
  attachment,
  isCover,
  onOpen,
}: {
  readonly attachment: Attachment;
  readonly isCover: boolean;
  readonly onOpen: () => void;
}): React.JSX.Element {
  const t = useT();
  const src = useAttachmentImage(attachment.id, true);
  return (
    <button
      type="button"
      aria-label={t("attach.open", { name: attachment.name })}
      onClick={onOpen}
      className="bg-content/5 relative aspect-square overflow-hidden rounded-xl"
    >
      {src !== undefined && (
        <img src={src} alt="" decoding="async" className="size-full object-cover" />
      )}
      {isCover && (
        <span className="absolute bottom-1 left-1 rounded-full bg-black/55 px-2 py-0.5 text-[11px] font-medium text-white">
          {t("attach.cover")}
        </span>
      )}
    </button>
  );
}

/** One non-photo file: tap to save a copy out, the bin to let it go. */
function FileRow({
  attachment,
  onDelete,
  busy,
}: {
  readonly attachment: Attachment;
  readonly onDelete: () => void;
  readonly busy: boolean;
}): React.JSX.Element {
  const t = useT();
  const [language] = useLanguage();
  // Deleting a file cannot be undone, so the bin asks once by turning red.
  const [armed, setArmed] = useState(false);
  const save = useMutation({ mutationFn: () => exportAttachment(attachment.id) });

  return (
    <li data-panel="" className="bg-content/5 flex items-center gap-2 rounded-xl py-1 pr-1 pl-3">
      <button
        type="button"
        aria-label={t("attach.save", { name: attachment.name })}
        disabled={save.isPending}
        onClick={() => {
          save.mutate();
        }}
        className="flex min-h-11 min-w-0 flex-1 items-center gap-3 text-left disabled:opacity-40"
      >
        {isImage(attachment) ? (
          <ImageOff className="size-5 shrink-0 opacity-70" />
        ) : (
          <FileText className="size-5 shrink-0 opacity-70" />
        )}
        <span className="flex min-w-0 flex-col">
          <span className="truncate text-sm font-medium">{attachment.name}</span>
          <span className="text-xs opacity-60">{formatSize(attachment.sizeBytes, language)}</span>
        </span>
        <Download className="ml-auto size-4 shrink-0 opacity-60" />
      </button>
      <button
        type="button"
        aria-label={t("attach.delete", { name: attachment.name })}
        disabled={busy}
        onClick={() => {
          if (armed) {
            onDelete();
          } else {
            setArmed(true);
          }
        }}
        onBlur={() => {
          setArmed(false);
        }}
        className={`flex size-11 shrink-0 items-center justify-center rounded-lg disabled:opacity-40 ${
          armed ? "bg-danger text-white" : "opacity-60"
        }`}
      >
        <Trash2 className="size-4" />
      </button>
    </li>
  );
}

/**
 * A photo, full screen, with what can be done to it: make it the cover, save a
 * copy out, delete it.
 */
function Viewer({
  attachment,
  isCover,
  onCover,
  onDelete,
  onClose,
}: {
  readonly attachment: Attachment;
  readonly isCover: boolean;
  readonly onCover: (next: boolean) => void;
  readonly onDelete: () => void;
  readonly onClose: () => void;
}): React.JSX.Element {
  const t = useT();
  const thumb = useAttachmentImage(attachment.id, true);
  const full = useAttachmentImage(attachment.id, false);
  const [armed, setArmed] = useState(false);
  const save = useMutation({ mutationFn: () => exportAttachment(attachment.id) });

  useBackGuard(true, onClose);

  const action =
    "flex min-h-11 items-center gap-2 rounded-full bg-white/12 px-4 text-sm font-medium text-white disabled:opacity-40";

  return (
    <div
      role="dialog"
      aria-label={attachment.name}
      className="fixed inset-0 z-50 flex flex-col bg-black/95 pt-[env(safe-area-inset-top)] pb-[env(safe-area-inset-bottom)]"
    >
      <div className="flex items-center gap-2 p-2">
        <p className="min-w-0 flex-1 truncate px-2 text-sm text-white/80">{attachment.name}</p>
        <button
          type="button"
          aria-label={t("attach.close")}
          onClick={onClose}
          className="flex size-11 items-center justify-center rounded-full text-white"
        >
          <X className="size-5" />
        </button>
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center p-2">
        {(full ?? thumb) !== undefined && (
          <img src={full ?? thumb} alt="" className="max-h-full max-w-full object-contain" />
        )}
      </div>
      <div className="flex flex-wrap items-center justify-center gap-2 p-3">
        <button
          type="button"
          aria-pressed={isCover}
          onClick={() => {
            onCover(!isCover);
          }}
          className={action}
        >
          <ImageIcon className="size-4" />
          {isCover ? t("attach.removeCover") : t("attach.makeCover")}
        </button>
        <button
          type="button"
          disabled={save.isPending}
          onClick={() => {
            save.mutate();
          }}
          className={action}
        >
          <Download className="size-4" />
          {t("attach.saveShort")}
        </button>
        <button
          type="button"
          aria-label={t("attach.delete", { name: attachment.name })}
          onClick={() => {
            if (armed) {
              onDelete();
            } else {
              setArmed(true);
            }
          }}
          className={`${action} ${armed ? "bg-danger" : ""}`}
        >
          <Trash2 className="size-4" />
          {armed ? t("attach.confirmDelete") : t("attach.deleteShort")}
        </button>
      </div>
    </div>
  );
}

/**
 * The note's photos and files, under the text.
 *
 * Photos are a grid of thumbnails, the way a gallery shows them; everything
 * else is a list of names, because a PDF's first page at thumbnail size says
 * less than its file name does.
 */
export function AttachmentGallery({
  noteId,
  cover,
  onCover,
  viewing,
  onView,
}: {
  readonly noteId: NoteId;
  readonly cover: string | null;
  readonly onCover: (id: string | null) => void;
  /** The photo open in the viewer, lifted up so the cover can open it too. */
  readonly viewing: string | null;
  readonly onView: (id: string | null) => void;
}): React.JSX.Element | null {
  const t = useT();
  const client = useQueryClient();
  const attachments = useNoteAttachments(noteId);

  const remove = useMutation({
    mutationFn: deleteAttachment,
    onSuccess: async (_, id) => {
      if (cover === id) {
        // The core has already let go of it; this keeps the screen in step.
        onCover(null);
      }
      onView(null);
      client.removeQueries({ queryKey: ["attachment-data", id] });
      await client.invalidateQueries({ queryKey: attachmentsKey(noteId) });
    },
  });

  const items = attachments.data ?? [];
  const photos = items.filter(isShowable);
  const others = items.filter((item) => !isShowable(item));
  const open = photos.find((item) => item.id === viewing) ?? null;

  if (items.length === 0) {
    return null;
  }

  return (
    <section aria-label={t("attach.title")} className="flex flex-col gap-2 pt-2">
      {photos.length > 0 && (
        <div className="grid grid-cols-3 gap-2">
          {photos.map((photo) => (
            <Thumb
              key={photo.id}
              attachment={photo}
              isCover={cover === photo.id}
              onOpen={() => {
                onView(photo.id);
              }}
            />
          ))}
        </div>
      )}
      {others.length > 0 && (
        <ul className="flex flex-col gap-2">
          {others.map((file) => (
            <FileRow
              key={file.id}
              attachment={file}
              busy={remove.isPending}
              onDelete={() => {
                remove.mutate(file.id);
              }}
            />
          ))}
        </ul>
      )}
      {remove.error !== null && (
        <p role="alert" className="text-danger text-sm">
          {describeError(remove.error, t)}
        </p>
      )}
      {open !== null && (
        <Viewer
          attachment={open}
          isCover={cover === open.id}
          onCover={(next) => {
            onCover(next ? open.id : null);
          }}
          onDelete={() => {
            remove.mutate(open.id);
          }}
          onClose={() => {
            onView(null);
          }}
        />
      )}
    </section>
  );
}

/**
 * The cover across the top of the note, the picture its card shows.
 *
 * The thumbnail is already cached from the library, so it is drawn at once and
 * the original replaces it when it arrives — no blank box in between.
 */
export function NoteCover({
  id,
  onOpen,
}: {
  readonly id: string;
  readonly onOpen: () => void;
}): React.JSX.Element {
  const t = useT();
  const thumb = useAttachmentImage(id, true);
  const full = useAttachmentImage(id, false);
  const src = full ?? thumb;
  return (
    <button
      type="button"
      aria-label={t("attach.cover")}
      onClick={onOpen}
      className="bg-content/5 aspect-[16/9] w-full overflow-hidden rounded-2xl"
    >
      {src !== undefined && <img src={src} alt="" className="size-full object-cover" />}
    </button>
  );
}
