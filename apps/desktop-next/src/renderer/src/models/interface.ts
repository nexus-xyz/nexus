import { call } from '@/services/platform'
import { setArrangement } from './registry'

// "Restore default interface": the way back from a theme, a layout or a background that went wrong. The command
// (`interface.restore`), its row in Settings › Appearance and the app menu all call `restoreDefaultInterface`.
// It deletes nothing: an imported or chosen color theme stays in the account, and this device only stops wearing it
// until the person chooses one again.

export { defaultInterface } from './surface'

const restorers = new Set<() => void>()

/** What a feature puts back to the default (features/appearance/register.ts). */
export const onRestore = (restore: () => void) => void restorers.add(restore)

/** The layout, the colors and the background as they come. Again does nothing more. */
export function restoreDefaultInterface() {
  setArrangement(null)
  for (const restore of restorers) restore()
}

/** "Reopen normally": the default interface ends for the whole app, and its windows load again with the person's. */
export const leaveDefaultInterface = () => void call('app.leaveDefaultInterface').catch(() => {})
