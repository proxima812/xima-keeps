import { z } from "zod";

import { callCommand } from "@/shared/api/command";
import type { NoteId } from "@/shared/types/ids";

export const attachmentSchema = z.object({
  id: z.string().min(1),
  noteId: z.string().nullable(),
  name: z.string(),
  mime: z.string(),
  sizeBytes: z.number().int(),
  hasThumbnail: z.boolean(),
  createdAt: z.number().int(),
});

export type Attachment = z.infer<typeof attachmentSchema>;

/** Mirrors `MAX_ATTACHMENT_BYTES` in the core. */
export const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024;

/** A photo wider or taller than this is re-encoded before it is stored. */
const MAX_PHOTO_SIDE = 2560;
/** Card-sized: two columns on a phone, at the screen's density. */
const THUMBNAIL_SIDE = 480;

export function isImage(attachment: Pick<Attachment, "mime">): boolean {
  return attachment.mime.startsWith("image/");
}

export async function listAttachments(noteId: NoteId): Promise<Attachment[]> {
  return callCommand("attachments_list_for_note", z.array(attachmentSchema), { noteId });
}

/** The file, or its card-sized copy, as a `data:` URL. */
export async function readAttachment(id: string, thumbnail: boolean): Promise<string> {
  return callCommand("attachments_read", z.string(), { id, thumbnail });
}

export async function deleteAttachment(id: string): Promise<null> {
  return callCommand("attachments_delete", z.null(), { id });
}

/** Opens the system «save to» picker. Answers whether a copy was made. */
export async function exportAttachment(id: string): Promise<boolean> {
  return callCommand("attachments_export", z.boolean(), { id });
}

function base64Of(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  // In slices: spreading a whole photo into `fromCharCode` overflows the stack.
  let binary = "";
  const step = 0x8000;
  for (let start = 0; start < bytes.length; start += step) {
    binary += String.fromCharCode(...bytes.subarray(start, start + step));
  }
  return btoa(binary);
}

async function encode(
  bitmap: ImageBitmap,
  longest: number,
  quality: number,
): Promise<ArrayBuffer | null> {
  const scale = Math.min(1, longest / Math.max(bitmap.width, bitmap.height));
  const width = Math.max(1, Math.round(bitmap.width * scale));
  const height = Math.max(1, Math.round(bitmap.height * scale));
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (context === null) {
    return null;
  }
  // JPEG has no transparency; white is what a transparent PNG looks like on
  // the paper-coloured themes, and better than the black a canvas defaults to.
  context.fillStyle = "#fff";
  context.fillRect(0, 0, width, height);
  context.drawImage(bitmap, 0, 0, width, height);
  const blob = await new Promise<Blob | null>((resolve) => {
    canvas.toBlob(resolve, "image/jpeg", quality);
  });
  return blob === null ? null : blob.arrayBuffer();
}

function jpegName(name: string): string {
  const dot = name.lastIndexOf(".");
  return `${dot > 0 ? name.slice(0, dot) : name}.jpg`;
}

/**
 * Attaches one picked file to a note.
 *
 * A photo is decoded here, where a canvas is at hand: a card-sized thumbnail is
 * always made, and a camera-sized original is brought down to something a
 * phone can show without stalling. Anything the WebView cannot decode — a PDF,
 * a HEIC on an older Android — is stored exactly as picked.
 *
 * @throws {RangeError} when the file is over the size limit.
 */
export async function addAttachment(noteId: NoteId, file: File): Promise<Attachment> {
  let name = file.name === "" ? "file" : file.name;
  let mime = file.type === "" ? "application/octet-stream" : file.type;
  let data: ArrayBuffer | null = null;
  let thumbnail: ArrayBuffer | null = null;

  if (mime.startsWith("image/") && mime !== "image/svg+xml") {
    try {
      const bitmap = await createImageBitmap(file);
      thumbnail = await encode(bitmap, THUMBNAIL_SIDE, 0.8);
      const tooBig = Math.max(bitmap.width, bitmap.height) > MAX_PHOTO_SIDE;
      // A GIF would lose its animation, so it keeps its own bytes.
      if (tooBig && mime !== "image/gif") {
        data = await encode(bitmap, MAX_PHOTO_SIDE, 0.88);
        if (data !== null) {
          name = jpegName(name);
          mime = "image/jpeg";
        }
      }
      bitmap.close();
    } catch {
      // Not decodable here: kept as a file, shown with a file icon.
      thumbnail = null;
    }
  }

  data ??= await file.arrayBuffer();
  if (data.byteLength > MAX_ATTACHMENT_BYTES) {
    throw new RangeError(name);
  }

  return callCommand("attachments_add", attachmentSchema, {
    request: {
      noteId,
      name,
      mime,
      data: base64Of(data),
      thumbnail: thumbnail === null ? null : base64Of(thumbnail),
    },
  });
}

/** «1,2 МБ», in the reader's own number format. */
export function formatSize(bytes: number, locale: string): string {
  const units = ["B", "KB", "MB", "GB"] as const;
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 10 ? 0 : 1;
  return `${value.toLocaleString(locale, { maximumFractionDigits: digits })} ${units[unit] ?? "B"}`;
}
