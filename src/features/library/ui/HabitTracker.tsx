import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Flame } from "lucide-react";

import { describeError } from "@/shared/api/errors";
import { useLanguage, useT } from "@/shared/i18n";
import type { NoteId } from "@/shared/types/ids";

import { dayKey, habitsProgress, toggleHabitDay } from "../api";

/** Five weeks: enough to see a pattern, small enough to tap a day on a phone. */
const DAYS_SHOWN = 35;

function daysBack(today: Date, count: number): readonly Date[] {
  return Array.from({ length: count }, (_, index) => {
    const day = new Date(today);
    day.setDate(today.getDate() - (count - 1 - index));
    return day;
  });
}

/**
 * A habit: the big «done today» button, the run so far, and the last five weeks
 * as squares that can each be tapped — a forgotten Tuesday can be put right on
 * Wednesday.
 */
export function HabitTracker({ noteId }: { readonly noteId: NoteId }): React.JSX.Element {
  const t = useT();
  const [language] = useLanguage();
  const client = useQueryClient();
  const today = new Date();
  const key = ["habits", "one", noteId, dayKey(today)] as const;

  const progress = useQuery({
    queryKey: key,
    queryFn: async () => (await habitsProgress([noteId], today))[noteId] ?? null,
  });

  const toggle = useMutation({
    mutationFn: (day: string) => toggleHabitDay(noteId, day),
    onSuccess: async () => {
      await Promise.all([
        client.invalidateQueries({ queryKey: key }),
        // The streak on the card in the library moves too.
        client.invalidateQueries({ queryKey: ["habits"] }),
      ]);
    },
  });

  const kept = new Set(progress.data?.days ?? []);
  const doneToday = progress.data?.doneToday ?? false;
  const streak = progress.data?.streak ?? 0;
  const weekday = new Intl.DateTimeFormat(language, { weekday: "short" });
  const dayLabel = new Intl.DateTimeFormat(language, { day: "numeric", month: "long" });

  return (
    <section
      aria-label={t("habit.title")}
      data-panel=""
      className="bg-surface-sunken flex flex-col gap-3 rounded-2xl p-4"
    >
      <div className="flex items-center gap-3">
        <button
          type="button"
          aria-pressed={doneToday}
          disabled={toggle.isPending || progress.isPending}
          onClick={() => {
            toggle.mutate(dayKey(today));
          }}
          className={`flex min-h-12 flex-1 items-center justify-center gap-2 rounded-xl px-4 font-semibold transition-colors disabled:opacity-50 ${
            doneToday ? "bg-accent text-accent-content" : "bg-surface-raised text-content"
          }`}
        >
          <Check className="size-5" />
          {doneToday ? t("habit.doneToday") : t("habit.markToday")}
        </button>
        <p className="flex shrink-0 items-center gap-1 text-sm font-medium tabular-nums">
          <Flame className={`size-5 ${streak > 0 ? "text-accent" : "opacity-40"}`} />
          {t("habit.streak", { count: streak })}
        </p>
      </div>

      <div className="grid grid-cols-7 gap-1.5">
        {daysBack(today, DAYS_SHOWN).map((day) => {
          const id = dayKey(day);
          const done = kept.has(id);
          return (
            <button
              key={id}
              type="button"
              aria-pressed={done}
              aria-label={dayLabel.format(day)}
              title={`${weekday.format(day)}, ${dayLabel.format(day)}`}
              disabled={toggle.isPending}
              onClick={() => {
                toggle.mutate(id);
              }}
              className={`aspect-square rounded-lg text-[11px] tabular-nums transition-colors ${
                done ? "bg-accent text-accent-content" : "bg-content/8 text-content-muted"
              } ${id === dayKey(today) ? "ring-accent ring-2" : ""}`}
            >
              {day.getDate()}
            </button>
          );
        })}
      </div>

      {(progress.error ?? toggle.error) !== null && (
        <p role="alert" className="text-danger text-sm">
          {describeError(progress.error ?? toggle.error, t)}
        </p>
      )}
    </section>
  );
}
