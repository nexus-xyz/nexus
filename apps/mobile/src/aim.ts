import { useEffect, useMemo } from "react";

/** How long a button is up before a tap on it counts, as on the desktop (`nexus-desktop-ui`'s `aimed`). */
export const AIMING_MS = 350;

/**
 * A tap on a button that allows something counts only once the person can have aimed at it: a card can come up under a
 * finger that was about to tap what was there before. VoiceOver and TalkBack activate a button without a touch, and
 * they always count.
 */
export class Aim {
  private since = Number.POSITIVE_INFINITY;
  private early = false;

  constructor(private readonly now: () => number = () => performance.now()) {}

  /** The button is on screen. */
  shown() {
    this.since = this.now();
  }

  /** A finger went down on the button. */
  down() {
    this.early = this.now() - this.since < AIMING_MS;
  }

  /** Whether the tap that ends now counts. */
  takes(): boolean {
    const early = this.early;
    this.early = false;
    return !early;
  }
}

/** The handlers of a button that allows `request`: another request, or the same one back on screen, waits again. */
export function useAimed(request: string): (allow: () => void) => { onPressIn: () => void; onPress: () => void } {
  const aim = useMemo(() => new Aim(), [request]);
  useEffect(() => aim.shown(), [aim]);
  return (allow) => ({
    onPressIn: () => aim.down(),
    onPress: () => {
      if (aim.takes()) allow();
    },
  });
}
