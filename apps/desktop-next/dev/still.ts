import type { Locator } from 'playwright-core'

/** Waits until nothing in the element moves. A move that another one replaces ends too, so its new one is waited for. */
export const still = (one: Locator): Promise<void> =>
  one.evaluate(async (el) => {
    for (;;) {
      // A spinner never ends.
      const moving = el.getAnimations({ subtree: true }).filter((each) => each.playState !== 'finished' && each.effect?.getComputedTiming().endTime !== Infinity)
      if (moving.length === 0) return
      await Promise.allSettled(moving.map((each) => each.finished))
    }
  })
