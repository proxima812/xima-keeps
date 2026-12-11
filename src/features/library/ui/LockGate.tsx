import { Lock } from "lucide-react";
import { useEffect, useState } from "react";

import { useT } from "@/shared/i18n";
import { authenticate } from "@/shared/platform/launch";

/**
 * Notes unlocked since the app last went to the background.
 *
 * Kept for the session rather than per screen, so following a link out of a
 * locked note and coming back does not ask again — but cleared the moment the
 * app is hidden: a phone put down on a table is exactly when the lock matters.
 */
const unlocked = new Set<string>();

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") {
      unlocked.clear();
    }
  });
}

export function isUnlocked(id: string): boolean {
  return unlocked.has(id);
}

export function markUnlocked(id: string): void {
  unlocked.add(id);
}

/**
 * The screen a locked note shows instead of itself, until the device's own
 * lock — fingerprint, face or PIN — says the person holding it is its owner.
 * The prompt opens by itself; the button is for after a cancelled one.
 */
export function LockGate({
  noteId,
  title,
  onUnlocked,
  onBack,
}: {
  readonly noteId: string;
  readonly title: string;
  readonly onUnlocked: () => void;
  readonly onBack: () => void;
}): React.JSX.Element {
  const t = useT();
  const [asking, setAsking] = useState(false);
  const [refused, setRefused] = useState(false);

  const ask = (): void => {
    setAsking(true);
    setRefused(false);
    authenticate(t("lock.promptTitle"), title)
      .then((answer) => {
        if (answer.ok) {
          markUnlocked(noteId);
          onUnlocked();
        } else {
          setRefused(true);
        }
      })
      .catch(() => {
        setRefused(true);
      })
      .finally(() => {
        setAsking(false);
      });
  };

  // Opened on arrival: tapping a locked note already said «open it».
  useEffect(ask, []);

  return (
    <main className="mx-auto flex w-full max-w-md flex-1 flex-col items-center justify-center gap-4 p-6 text-center">
      <Lock className="text-content-muted size-10" />
      <p className="text-lg font-semibold">{title === "" ? t("common.untitled") : title}</p>
      <p className="text-content-muted text-sm">{t("lock.gateHint")}</p>
      {refused && <p className="text-danger text-sm">{t("lock.refused")}</p>}
      <button
        type="button"
        disabled={asking}
        onClick={ask}
        className="bg-accent text-accent-content min-h-12 rounded-xl px-6 font-semibold disabled:opacity-50"
      >
        {t("lock.unlock")}
      </button>
      <button type="button" onClick={onBack} className="text-content-muted min-h-11 px-4 text-sm">
        {t("common.back")}
      </button>
    </main>
  );
}
