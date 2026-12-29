import { call } from '@/services/platform'
import { setArrangement } from './registry'

// "Restore default interface": the way back from a theme, a layout or a background that went wrong. The command
// (`interface.restore`, also in the palette) and its row in Settings › Appearance call `restoreDefaultInterface`. That
// asks main to push `app.restoreDefaultInterface` to every open window, this one too; the app menu sends the same push
// (src/main/index.ts). Each window then runs `restoreHere` (models/start.ts listens).
// It deletes nothing: an imported or chosen color theme stays in the account, and this device only stops wearing it
// until the person chooses one again.

export { defaultInterface } from './surface'

const restorers = new Set<() => void>()

/**
 * What a feature puts back to the default when the person restores it, in every open window (features/appearance/
 * register.ts). Returns the function that stops it.
 */
export function onRestore(restore: () => void) {
  restorers.add(restore)
  return () => void restorers.delete(restore)
}

/** This window's layout, colors and background as they come. Again does nothing more. */
export function restoreHere() {
  setArrangement(null)
  for (const restore of restorers) restore()
}

/** In every open window. Main not answering: at least this one. */
export const restoreDefaultInterface = () => void call('app.restoreDefaultInterface').catch(restoreHere)

/** "Reopen normally": the default interface ends for the whole app, and its windows load again with the person's. */
export const leaveDefaultInterface = () => void call('app.leaveDefaultInterface').catch(() => {})
