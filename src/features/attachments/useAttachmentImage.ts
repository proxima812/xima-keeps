import { useQuery } from "@tanstack/react-query";

import { readAttachment } from "./api";

/**
 * A stored picture as something an `<img>` can show.
 *
 * An attachment never changes once written — a new picture is a new id — so
 * the answer is cached for good and every card showing the same cover shares
 * one read.
 */
export function useAttachmentImage(id: string | null, thumbnail: boolean): string | undefined {
  const image = useQuery({
    queryKey: ["attachment-data", id, thumbnail],
    queryFn: () => readAttachment(id ?? "", thumbnail),
    enabled: id !== null,
    staleTime: Infinity,
    // Originals are big; only thumbnails are worth keeping around after the
    // viewer that asked for one has closed.
    gcTime: thumbnail ? 30 * 60_000 : 60_000,
  });
  return image.data;
}
