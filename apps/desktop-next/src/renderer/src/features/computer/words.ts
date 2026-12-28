/** A limit that the settings file has and the list does not stays a choice. 0 is no limit. */
export function wakeChoices(now?: number) {
  const limits = [...new Set([1, 3, 5, 10, 25, 50, 100, ...(now ? [now] : [])])].sort((a, b) => a - b)
  return [{ value: '0', label: 'No limit' }, ...limits.map((one) => ({ value: String(one), label: one === 1 ? 'Once' : `${one} times` }))]
}

export function idleChoices(now?: number) {
  const days = [...new Set([7, 14, 30, 60, 90, ...(now ? [now] : [])])].sort((a, b) => a - b)
  return [{ value: '0', label: 'Never' }, ...days.map((one) => ({ value: String(one), label: one === 1 ? 'After 1 day' : `After ${one} days` }))]
}

/** The events that a hook can wait for, in the order they come in a session. */
export const EVENTS: Record<string, string> = { turnFinished: 'Turn finished', needsYou: 'Needs input', checkFailed: 'Check failed', settled: 'Pull request merged', snoozed: 'Snoozed', archived: 'Archived' }

export const LONGEST = 600
/** What is wrong with a hook's time limit, as typed. */
export const wrongTime = (typed: string) => (/^\d+$/.test(typed.trim()) && Number(typed) >= 1 && Number(typed) <= LONGEST ? '' : `Enter a number from 1 to ${LONGEST}.`)
