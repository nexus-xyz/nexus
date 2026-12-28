import { ask } from './change'
import { retryLocal, useConnection } from './connection'
import { openOverlay } from './overlay'
import { surface } from './surface'

// The engine's store of sign-ins and keys can become one that never opens again, as when Windows gave the person new
// keys. The engine makes a new one on the person's yes only, and leaves the old file on the disk.

export const isLost = (error: unknown) => (error as { code?: string } | null)?.code === 'store_unreadable'

export const askForFreshStore = () =>
  openOverlay('confirm', {
    ask: {
      title: "Nexus can't open the sign-in and keys saved on this computer",
      body: "Start fresh? You'll need to enter your MCP server keys and provider keys again.",
      action: 'Start fresh',
      cancel: 'Not now',
      run: async () => {
        await ask('local', 'startFreshStore', {})
        // It signs the engine in again, which keeps the sign-in from now on.
        await retryLocal()
      },
    },
  })

/** Asks once when the engine says it. "Not now" holds until the app starts again; the MCP settings ask too. */
export function watchStore() {
  if (surface !== 'app') return
  let asked = false
  useConnection.subscribe(({ storeBroken }) => {
    if (!storeBroken || asked) return
    asked = true
    askForFreshStore()
  })
}
