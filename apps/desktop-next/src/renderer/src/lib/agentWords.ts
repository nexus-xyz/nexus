// What an agent may do on its own and who pays, in the words that a request's card and the Schedules page share.

import { paidThroughNexus } from './payers'

export const NEVER_ASKS = 'bypassPermissions'
// "Auto" alone is the model that Nexus picks.
export const AUTO_APPROVE = 'Auto-approve'
const MODES: Record<string, string> = { default: 'Ask first', auto: AUTO_APPROVE, acceptEdits: 'Edit files', plan: 'Plan only', [NEVER_ASKS]: 'Do everything' }
/** The name of a permission mode: the same for every agent, wherever it shows. */
export const modeName = (mode: string) => MODES[mode] ?? mode
/** Where nobody watches, the one that never asks says so. */
export const modeWords = (mode: string) => (mode === NEVER_ASKS ? `${modeName(mode)}: never asks` : modeName(mode))
export const payWords = (provider: string, agent: string) =>
  provider === 'nexus' ? paidThroughNexus(agent) : provider === 'subscription:claude:own' ? 'Your Claude plan' : provider === 'subscription:codex:own' ? 'Your ChatGPT plan' : provider
