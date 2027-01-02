import type { Policy } from '@shared/rest/incognito'
import type { Model } from '@shared/rest/policy'

// What incognito says and allows, as plain functions: the views call them, and the tests do.

/** What runs the chat, as the line under the box names it. */
export type Backend = 'local' | 'key' | 'plan' | 'cloud'

export const FOOTNOTE: Record<Backend, string> = {
  local: 'Runs on this device. Nothing is saved.',
  key: "Nexus keeps nothing. Your provider's terms apply.",
  plan: "Nexus keeps nothing. Your Claude/ChatGPT plan's terms apply.",
  cloud: 'Deleted when you close it. Billing keeps token counts only.',
}

export const SAYS = {
  on: 'Incognito on. This chat will not be saved.',
  off: 'Incognito off.',
  pill: 'Incognito · not saved',
  title: 'Incognito chat',
  session: 'Incognito session',
  locked: 'The host keeps requests',
  ask: 'Ask privately',
  reply: 'Reply privately',
} as const

/** What the hero promises. The last fact is the backend's own: only Nexus's cloud picks zero-retention models. */
const OWN_FACT: Record<Backend, string> = {
  cloud: 'Zero-retention models only',
  plan: "Your plan's terms apply",
  key: "Your provider's terms apply",
  local: 'Nothing leaves this device',
}
export const factsOf = (backend: Backend, chat: boolean) => [chat ? 'Not saved to your chats' : 'Not saved to your sessions', 'No memory used or saved', OWN_FACT[backend]]

/** The 30 minutes after which a quiet chat goes, as Gateway's sweep does. */
export const IDLE_MS = 30 * 60_000

/**
 * What runs a start. `cloud`: its words go to Nexus's cloud. `provider`: the engine's provider id, such as `nexus`,
 * `subscription:claude:own` or an own key's id. A local model is anything else.
 */
export function backendOf({ cloud, provider }: { cloud: boolean; provider?: string | null }): Backend {
  if (cloud || provider === 'nexus') return 'cloud'
  if (!provider || provider.startsWith('subscription:')) return 'plan'
  return /key/i.test(provider) ? 'key' : 'local'
}

/**
 * Whether New session offers incognito. A chat in Nexus's cloud follows the organization: a Gateway that does not say
 * offers none. A session asks its engine, which says `incognito` when it can run one.
 */
export function offered({ chat, policy, engine }: { chat: boolean; policy: Policy | null | undefined; engine: boolean }): boolean {
  return chat ? !!policy && policy !== 'off' : engine
}

/** Every new chat is incognito: the person cannot turn it off. */
export const forced = (policy: Policy | null | undefined) => policy === 'required'

/** A model that a host may keep requests of runs no incognito chat. */
export const lockedIn = (model: { zdr: boolean }) => !model.zdr

/** The chat models, split by whether a host may keep requests. */
export function modelsFor(all: readonly Model[]) {
  const chat = all.filter((one) => one.allowed && !one.comingSoon && !one.service && (one.surfaces.length === 0 || one.surfaces.includes('chat')))
  return { open: chat.filter((one) => !lockedIn(one)), locked: chat.filter(lockedIn) }
}

/** Closing asks first only when there is something to lose. */
export const asksToClose = (turns: readonly unknown[]) => turns.length > 0
