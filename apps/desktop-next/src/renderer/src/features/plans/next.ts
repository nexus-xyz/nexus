import type { PlanMaker } from '@/models/plans'
import type { AgentStatus } from '@shared/nexus-kit/protocol/types'

// The one next step of an agent on this computer, the same in the first run and in Settings. Pure.

export type Next =
  /** The core cannot install or update an agent, so its maker's command goes to the person's terminal. */
  | { kind: 'install'; command: string }
  | { kind: 'connect' }

type Facts = Pick<PlanMaker, 'missing' | 'install' | 'signsIn' | 'accounts'>
/** Undefined: nothing to do, or nothing that this app can do. */
export function nextStep({ missing, install, signsIn, accounts }: Facts): Next | undefined {
  if (missing) return install ? { kind: 'install', command: install } : undefined
  return signsIn && !accounts.some(({ connected, off }) => connected || off) ? { kind: 'connect' } : undefined
}

/** An agent that runs on no plan of its own, such as OpenCode: how it is here, and its step. */
export function bareAgent({ install, checkedAt }: AgentStatus): { line: string; wrong?: true; next?: Next } {
  if (!checkedAt) return { line: 'Checking…' }
  if (install.state === 'missing') return { line: 'Not installed', next: nextStep({ missing: true, install: install.command || undefined, signsIn: false, accounts: [] }) }
  if (install.problem) return { line: install.problem, wrong: true }
  return { line: install.state === 'installed' ? ['Installed', install.version].filter(Boolean).join(', ') : "Couldn't check it" }
}
