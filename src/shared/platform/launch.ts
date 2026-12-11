import { invoke } from "@tauri-apps/api/core";
import { z } from "zod";

/**
 * The launch plugin: what the app was opened with, the device lock, and the
 * home-screen widget. Called straight from the WebView, like dictation, so its
 * answers are plain objects rather than the core's envelope.
 */

const sharedFileSchema = z.object({
  name: z.string(),
  mime: z.string(),
  /** The file, base64. */
  data: z.string(),
});

export type SharedFile = z.infer<typeof sharedFileSchema>;

const launchSchema = z.object({
  kind: z.enum(["share", "open_note", "new_note", "today"]).optional(),
  noteId: z.string().optional(),
  share: z
    .object({
      text: z.string(),
      subject: z.string(),
      files: z.array(sharedFileSchema),
    })
    .optional(),
});

export type LaunchRequest = z.infer<typeof launchSchema>;

/** What the app was opened with since last asked, if anything. Asking clears it. */
export async function takeLaunch(): Promise<LaunchRequest> {
  return launchSchema.parse(await invoke("plugin:launch|take_launch"));
}

const authSchema = z.object({ ok: z.boolean(), available: z.boolean() });

/**
 * The device's own lock: fingerprint, face, or the screen PIN.
 *
 * `available: false` means the phone has no lock to ask — the note opens, and
 * the screen can say why the lock did not stop it.
 */
export async function authenticate(
  title: string,
  subtitle: string,
): Promise<z.infer<typeof authSchema>> {
  return authSchema.parse(await invoke("plugin:launch|authenticate", { title, subtitle }));
}

export interface WidgetSnapshot {
  readonly title: string;
  readonly empty: string;
  readonly items: readonly { readonly id: string; readonly title: string; readonly pinned: boolean }[];
}

/** Replaces what the home-screen widget shows. Off-device it does nothing. */
export async function updateWidget(snapshot: WidgetSnapshot): Promise<void> {
  await invoke("plugin:launch|update_widget", { snapshot });
}

/** A shared file as the `File` the attachment upload already knows how to take. */
export function fileOf(shared: SharedFile): File {
  const binary = atob(shared.data);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return new File([bytes], shared.name, { type: shared.mime });
}
