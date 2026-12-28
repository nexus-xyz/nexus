// Ours, not Electron's own module.
// eslint-disable-next-line no-restricted-imports
import { electronPlatform } from './electron'
import type { Platform } from './types'

// `startPlatform` runs before anything else in main.tsx. Modules may use `platform()` only once the app runs, never
// while they load.

let current: Platform | undefined

export async function startPlatform(): Promise<void> {
  // The browser's never loads in the app.
  current = window.nexus ? electronPlatform() : (await import('./browser')).browserPlatform()
}

export function platform(): Platform {
  if (!current) throw new Error('The platform has not started.')
  return current
}

/** For tests. */
export const setPlatform = (fake: Platform) => (current = fake)

/** A typed call to the host process, to main (`app.*`) or to Gateway's REST API. */
export const call: Platform['call'] = (method, ...args) => platform().call(method, ...args)
/** A typed push. Returns the function that stops it. */
export const on: Platform['on'] = (event, listener) => platform().on(event, listener)

export type { Platform, Powers } from './types'
