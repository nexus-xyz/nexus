import type { Page } from 'playwright-core'

/** The pictures of one feature, by state. */
export type Shots = Record<
  string,
  {
    /** A file of dev/fake/worlds. */
    world?: string
    /** A console error that belongs to the picture, such as a refusal the view tells of. */
    refused?: string
    /** The address of the view, such as `/session/cs_login`. */
    path?: string
    /** More for the page's address, such as `&wallpaper`. */
    search?: string
    size?: [number, number]
    /** What this device remembers (models/settings.ts). */
    settings?: object
    /** Nobody is signed in, so a call to Nexus fails it: over HTTP or a socket, from the first moment. */
    alone?: true
    /** What to do before the picture, and what to wait for. */
    run?(page: Page): Promise<unknown>
  }
>

/** Waits until the app's window noted that it shows `session` (features/ask/shown.ts), and gives the place of that note. */
export const shownKey = async (page: Page, session: string): Promise<string> =>
  (await page.waitForFunction((session) => Object.keys(localStorage).find((key) => key.endsWith('/shown/now') && localStorage.getItem(key) === JSON.stringify(session)), session)).jsonValue() as Promise<string>
