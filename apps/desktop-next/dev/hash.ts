import type { Page } from 'playwright-core'

/** A hidden window draws no frames to look at. */
const HIDDEN = { polling: 100 }

/** The address of the page. A session that is only starting has one of its own until the server names it: that one is waited for. */
export async function hashOf(page: Page): Promise<string> {
  await page.waitForFunction(() => !location.hash.includes('/session/new_'), undefined, HIDDEN)
  return page.evaluate(() => location.hash)
}
/** A session is open, and its server knows it. */
export const inSession = (page: Page) => page.waitForFunction(() => /^#\/session\/(?!new_)/.test(location.hash), undefined, HIDDEN)
