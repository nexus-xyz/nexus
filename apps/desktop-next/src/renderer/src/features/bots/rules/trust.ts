import type { Trust } from '@shared/rest/bots'

// What a bot may send without asking: the website's four steps, the least first.

export const TRUST: readonly { value: Exclude<Trust, 'unknown'>; label: string; means: string }[] = [
  { value: 'never', label: 'Never sends', means: 'It sends nothing.' },
  { value: 'ask_first', label: 'Asks first', means: 'It asks you before it sends anything.' },
  { value: 'replies', label: 'Sends replies', means: 'It sends replies without asking.' },
  { value: 'trusted', label: 'Trusted', means: 'It sends without asking. Merging and deploying still wait for you.' },
]

const rank = (trust: Trust) => TRUST.findIndex(({ value }) => value === trust)

/** The question before a bot may do more without asking. `from` undefined: a new bot, which asks first until it is raised. */
export function raiseAsks(name: string, from: Trust | undefined, to: Trust | undefined): string | undefined {
  if (!to || rank(to) <= rank(from ?? 'ask_first')) return undefined
  return `Let ${name.trim() || 'this bot'} ${to === 'trusted' ? 'send without asking' : to === 'replies' ? 'send replies without asking' : 'ask you to send'}?`
}
