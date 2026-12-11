import { describe, expect, it } from "vitest";

import { presetOf, tagPaint } from "./presetTags";

describe("preset tags", () => {
  it("recognises a preset by name in any language, ignoring case", () => {
    expect(presetOf("важно")).toBe("important");
    expect(presetOf("Priority")).toBe("priority");
    expect(presetOf("работа")).toBeNull();
  });

  it("lets a chosen colour win over the name, and ignores one it does not know", () => {
    expect(tagPaint("работа", "ocean")).toBe("ocean");
    expect(tagPaint("Важно", "grape")).toBe("grape");
    expect(tagPaint("Важно", "no-such-palette")).toBe("important");
    expect(tagPaint("работа", null)).toBeNull();
  });
});
