import { describe, expect, it } from "vitest";

import { dayKey, noteLinkHref } from "./api";
import type { NoteId } from "@/shared/types/ids";

describe("library helpers", () => {
  it("writes the person's own calendar date, zero-padded", () => {
    expect(dayKey(new Date(2026, 0, 5, 23, 59))).toBe("2026-01-05");
  });

  it("links a note by its id", () => {
    expect(noteLinkHref("abc" as NoteId)).toBe("note://abc");
  });
});
