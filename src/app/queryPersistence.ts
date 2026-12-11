import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { z } from "zod";

import { noteSummarySchema, pageSchema } from "@/features/notes/api";
import { tagSchema } from "@/features/organisation/api";
import { noteWithRemindersSchema } from "@/features/reminders/api";

/**
 * The first screen, remembered between launches.
 *
 * A cold start used to paint «Загрузка…» until the core had opened the database
 * and answered; now the list the user saw last time is drawn straight away and
 * quietly replaced when the answer comes. Only what the library needs to draw
 * itself is kept — never a note's body: the editor must start from what the
 * core says, not from a copy that may be a launch out of date.
 *
 * Every entry is validated on the way back in, so a cache written by an older
 * build with a different shape is dropped rather than drawn.
 */

const STORAGE_KEY = "xkeeps.cache.v1";
const WRITE_DELAY_MS = 800;

interface Persisted {
  readonly key: QueryKey;
  readonly schema: z.ZodType;
}

const PERSISTED: readonly Persisted[] = [
  { key: ["notes", "active", ""], schema: pageSchema(noteSummarySchema) },
  { key: ["notes", "with-reminders"], schema: pageSchema(noteWithRemindersSchema) },
  { key: ["notes", "archived", "count"], schema: z.number().int() },
  { key: ["tags"], schema: z.array(tagSchema) },
];

function hashOf(key: QueryKey): string {
  return JSON.stringify(key);
}

const BY_HASH = new Map(PERSISTED.map((entry) => [hashOf(entry.key), entry]));

function restore(client: QueryClient): void {
  let stored: unknown;
  try {
    stored = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? "null");
  } catch {
    return;
  }
  if (typeof stored !== "object" || stored === null) {
    return;
  }

  for (const [hash, value] of Object.entries(stored)) {
    const entry = BY_HASH.get(hash);
    const parsed = entry?.schema.safeParse(value);
    if (entry !== undefined && parsed?.success === true) {
      // Dated at zero, so it is stale on arrival: drawn now, refetched now.
      client.setQueryData(entry.key, parsed.data, { updatedAt: 0 });
    }
  }
}

function write(client: QueryClient): void {
  const snapshot: Record<string, unknown> = {};
  for (const entry of PERSISTED) {
    const data = client.getQueryData(entry.key);
    if (data !== undefined) {
      snapshot[hashOf(entry.key)] = data;
    }
  }
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(snapshot));
  } catch {
    // Storage full or unavailable: the next launch simply waits for the core.
  }
}

/** Forgets the remembered screen, for when the data under it was replaced. */
export function forgetPersistedQueries(): void {
  try {
    window.localStorage.removeItem(STORAGE_KEY);
  } catch {
    // Nothing to forget.
  }
}

/** Restores the remembered queries and keeps them written as they change. */
export function persistQueries(client: QueryClient): void {
  restore(client);

  let timer: number | null = null;
  const flush = (): void => {
    if (timer !== null) {
      window.clearTimeout(timer);
      timer = null;
    }
    write(client);
  };

  client.getQueryCache().subscribe((event) => {
    if (
      event.type === "updated" &&
      event.action.type === "success" &&
      BY_HASH.has(event.query.queryHash)
    ) {
      if (timer !== null) {
        window.clearTimeout(timer);
      }
      timer = window.setTimeout(flush, WRITE_DELAY_MS);
    }
  });

  // Android may kill a backgrounded app without warning; the write that was
  // waiting for its timer goes now instead.
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden" && timer !== null) {
      flush();
    }
  });
}
