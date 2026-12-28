import type { Agent, PolicyView } from '@shared/rest/policy'

// The rule logic of the model policy page (GPUI policy/model.rs).

export type Mode = 'all' | 'only' | 'except' | 'patterns'

/** A provider wildcard (`deepseek/*`): one chip stands for the whole provider. */
export const isWildcard = (pattern: string) => /^[a-z0-9][a-z0-9._-]*\/\*$/i.test(pattern)

export function modeOf(allow: readonly string[], deny: readonly string[], known: (id: string) => boolean): Mode {
  const chips = (list: readonly string[]) => list.every((p) => known(p) || isWildcard(p))
  if (!allow.length && !deny.length) return 'all'
  if (!deny.length && chips(allow)) return 'only'
  if (!allow.length && chips(deny)) return 'except'
  return 'patterns'
}

export const lines = (text: string) =>
  text
    .split(/[\n,]/)
    .map((line) => line.trim())
    .filter(Boolean)

export interface Draft {
  allow: string[]
  deny: string[]
  defaultModel: string
  /** Only these: an empty allow list is sent too, and allows nothing. */
  only: boolean
}

/** The rule to send: the stored one with its lists and this agent's default replaced, the rest kept. */
export function ruleOf(view: PolicyView, agent: Agent, draft: Draft): Record<string, unknown> {
  const { allow: _allow, deny: _deny, defaults: _defaults, ...rest } = view.rule
  const defaults: Record<string, string> = { ...view.defaults }
  delete defaults[agent]
  if (draft.defaultModel) defaults[agent] = draft.defaultModel
  return { ...rest, ...(Object.keys(defaults).length && { defaults }), ...((draft.allow.length || draft.only) && { allow: draft.allow }), ...(draft.deny.length && { deny: draft.deny }) }
}

export function differs(view: PolicyView, agent: Agent, draft: Draft) {
  const same = (a: readonly string[], b: readonly string[]) => [...a].sort().join('\n') === [...b].sort().join('\n')
  return !same(draft.allow, view.allow) || !same(draft.deny, view.deny) || draft.defaultModel !== (view.defaults[agent] ?? '')
}

export function timeLeft(expiresAt: string, now: number) {
  const seconds = (Date.parse(expiresAt) - now) / 1000
  if (Number.isNaN(seconds)) return ''
  if (seconds <= 0) return 'expired'
  if (seconds < 60) return 'expires in under a minute'
  const minutes = Math.ceil(seconds / 60)
  if (minutes < 60) return `expires in ${minutes}m`
  const hours = Math.ceil(minutes / 60)
  return hours <= 24 ? `expires in ${hours}h` : `expires in ${Math.ceil(hours / 24)}d`
}
