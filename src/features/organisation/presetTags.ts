import { DICTIONARIES } from "@/shared/i18n/languages";
import type { StringKey } from "@/shared/i18n";

/**
 * Tags that come with the app, each with a mesh gradient of its own.
 *
 * A preset is not a different kind of tag: picking one makes (or reuses) an
 * ordinary tag with that name, so filtering, counting and deleting work the
 * same as for any other. What is special is only how it is drawn — and that is
 * decided by the name, so a tag someone typed as «важно» by hand lights up too.
 *
 * The name is matched in every language the app speaks, not just the current
 * one: a tag made in Russian keeps its colours after switching to English.
 */

export type PresetTagId = "important" | "priority" | "todo";

interface PresetTag {
  readonly id: PresetTagId;
  readonly labelKey: StringKey;
}

export const PRESET_TAGS: readonly PresetTag[] = [
  { id: "important", labelKey: "tag.important" },
  { id: "priority", labelKey: "tag.priority" },
  { id: "todo", labelKey: "tag.todo" },
];

const BY_NAME = new Map<string, PresetTagId>(
  PRESET_TAGS.flatMap((preset) =>
    Object.values(DICTIONARIES).map(
      (dictionary) => [dictionary[preset.labelKey].toLocaleLowerCase(), preset.id] as const,
    ),
  ),
);

/**
 * Every mesh a tag can wear. The first three belong to the presets; the rest
 * are there for tags people make themselves (`tags.color` holds the id).
 */
export const TAG_PALETTES = [
  "important",
  "priority",
  "todo",
  "ocean",
  "sunset",
  "grape",
  "gold",
] as const;

export type TagPalette = (typeof TAG_PALETTES)[number];

function isPalette(value: string): value is TagPalette {
  return (TAG_PALETTES as readonly string[]).includes(value);
}

/**
 * What a tag is painted with: the colour someone chose for it, else the
 * preset its name matches, else nothing.
 */
export function tagPaint(name: string, color: string | null | undefined): TagPalette | null {
  if (color != null && isPalette(color)) {
    return color;
  }
  return presetOf(name);
}

/** Which preset a tag name is, if any. Case is ignored, as the core does. */
export function presetOf(name: string): PresetTagId | null {
  return BY_NAME.get(name.trim().toLocaleLowerCase()) ?? null;
}

/** The class that paints a chip; see `.tag-mesh` in `global.css`. */
export function presetClass(id: TagPalette): string {
  return `tag-mesh tag-mesh-${id}`;
}
