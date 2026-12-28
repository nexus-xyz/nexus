import { Hand, ListTodo, Pencil, ShieldCheck, ShieldOff, Shield } from 'lucide-react'
import type { Choice } from '@shared/nexus-kit/protocol/types'
import { modeName, NEVER_ASKS } from '@/lib/agentWords'

// What each permission mode does, in one short line. Each agent has its own rules for a mode (the engine's
// harness/*.rs), so a line says only what is true for that agent: a check that blocks things is Claude's alone.

const DOES: Record<string, string> = {
  default: 'Asks before edits and commands',
  acceptEdits: 'Edits freely, asks before commands',
  plan: 'Plans first, changes nothing',
  auto: 'Rarely asks. The agent decides when.',
  [NEVER_ASKS]: 'Never asks. No safety checks.',
}
const OWN: Record<string, Record<string, string>> = {
  // After several blocks in a row it asks, and simple file commands count as edits.
  claude: { acceptEdits: 'Edits freely, asks before most commands', auto: 'Rarely asks. Risky actions are blocked.' },
  // It has no mode that asks for commands and not for edits.
  codex: { acceptEdits: 'The same as Ask first in Codex', auto: "Doesn't ask. Steps outside the project are checked." },
  opencode: { auto: 'Edits and runs commands. Asks outside the project.' },
  nexus: { auto: "Doesn't ask. No safety checks." },
  // Its ":ask-me" profile.
  muse: { acceptEdits: 'Asks you before it acts' },
}

export const modeDoes = (agent: string | null | undefined, mode: string): string | undefined => OWN[agent ?? '']?.[mode] ?? DOES[mode]
/** The names that agents give the modes themselves. They get one name each. An agent with settings of its own, such as "Agent managed", keeps that. */
const THEIRS = new Set(['Manual', 'Accept edits', 'Plan', 'Auto', 'Bypass permissions', 'Ask for approval', 'Approve for me', 'Full access'])
export const nameOf = ({ value, name }: Choice): string => (THEIRS.has(name) ? modeName(value) : name)

/** The modes a shortcut walks. The one that never asks is picked in its menu only, by its name. */
export const walked = (modes: readonly Choice[]) => modes.map(({ value }) => value).filter((value) => value !== NEVER_ASKS)

const ICONS = { plan: ListTodo, default: Hand, acceptEdits: Pencil, auto: ShieldCheck, bypassPermissions: ShieldOff }
export const modeIcon = (mode: string | null | undefined) => ICONS[mode as keyof typeof ICONS] ?? Shield

/** The choice after `now`, and the first after the last. */
export function after<T>(values: readonly T[], now: T): T | undefined {
  return values.length === 0 ? undefined : values[(values.indexOf(now) + 1) % values.length]
}
