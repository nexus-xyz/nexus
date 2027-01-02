import { call, platform } from '@/services/platform'

// What would be lost if this page went now. A part of the page that keeps something registers how to save it, and says
// when something waits. The app asks before it quits or closes the window (src/main/windows.ts).

/** Saves what waits. Answers how many files are not saved. */
type Save = () => Promise<number>
const savers = new Set<Save>()
let told = false

export function beforeLeaving(save: Save) {
  savers.add(save)
}

/** Main waits longer for a page where something waits, and only then asks the person about it. */
export function waits(yes: boolean) {
  if (yes === told || !platform().has.desktop) return
  told = yes
  void Promise.resolve(call('app.desktop.waiting', { waiting: yes })).catch(() => {})
}

export async function saveAll(): Promise<number> {
  const failed = await Promise.all([...savers].map((save) => save().catch(() => 1)))
  return failed.reduce((sum, one) => sum + one, 0)
}
