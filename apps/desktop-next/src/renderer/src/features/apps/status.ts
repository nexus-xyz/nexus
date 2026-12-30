import type { HostedApp } from '@shared/rest/apps'

type Tone = 'good' | 'waiting' | 'bad' | 'quiet'
const STATES: Record<string, [Tone, string]> = {
  '': ['quiet', 'Not deployed'],
  READY: ['good', 'Live'],
  ERROR: ['bad', 'Failed'],
  BLOCKED: ['bad', 'Blocked'],
  CANCELED: ['quiet', 'Canceled'],
}

/** How an app is, in a word. A state that is not known is one on its way. */
export const statusOf = ({ paused, state }: HostedApp): { tone: Tone; word: string } => {
  const [tone, word] = paused ? (['bad', 'Paused'] as const) : (STATES[state] ?? (['waiting', 'Deploying'] as const))
  return { tone, word }
}
export const deploying = (app: HostedApp) => !(app.state in STATES)

/** What was typed as a cap, as Gateway takes it. Undefined: no amount from $0.01 to $1,000,000 in whole cents. */
export function capOf(typed: string): string | undefined {
  const text = typed.trim().replace(/^\$/, '').replace(/,(?=\d{3}(\D|$))/g, '')
  const usd = Number(text)
  return /^\d+(\.\d{1,2})?$/.test(text) && usd >= 0.01 && usd <= 1_000_000 ? text : undefined
}
