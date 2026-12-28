import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { PlanApproval } from '@shared/contract'
import { configDir } from '../paths'

// `plans.json`, beside this app's settings: which plan accounts there are and whose. Never a token.

export interface Kept {
  /** Whose: a hash of the person at Gateway. Empty: nobody yet. */
  owner: string
  /** What this computer keeps. */
  approvals: PlanApproval[]
  /** What the server said last, so that a start without a network knows too. Of `org` only. */
  logins: PlanApproval[]
  org?: string
  /** The account on this computer that a login of the server was made for. */
  accounts: Record<string, string>
  /** The cloud sessions whose machines get a plan from this computer, and which one. */
  sessions: Record<string, string>
  /** The organizations where this app starts the person's bots on their plan (./bots.ts). */
  bots: string[]
  /** The sessions of bots' runs that it started, and when. */
  claims: Record<string, number>
}
export const nothingKept = (owner = ''): Kept => ({ owner, approvals: [], logins: [], accounts: {}, sessions: {}, bots: [], claims: {} })
const file = () => join(configDir(), 'plans.json')

const approvals = (value: unknown): PlanApproval[] => (Array.isArray(value) ? (value as Partial<PlanApproval>[]).filter((one): one is PlanApproval => typeof one?.id === 'string' && typeof one.agent === 'string' && typeof one.kept === 'string') : [])

export function readKept(): Kept {
  try {
    const kept = JSON.parse(readFileSync(file(), 'utf8')) as Partial<Kept>
    if (typeof kept.owner === 'string') return { owner: kept.owner, approvals: approvals(kept.approvals), logins: approvals(kept.logins), org: typeof kept.org === 'string' ? kept.org : undefined, accounts: { ...kept.accounts }, sessions: { ...kept.sessions }, bots: Array.isArray(kept.bots) ? kept.bots.filter((one) => typeof one === 'string') : [], claims: { ...kept.claims } }
  } catch {
    // Nothing yet.
  }
  return nothingKept()
}
export function writeKept(kept: Kept) {
  mkdirSync(configDir(), { recursive: true, mode: 0o700 })
  writeFileSync(`${file()}.new`, JSON.stringify(kept), { mode: 0o600 })
  renameSync(`${file()}.new`, file())
}
export const dropKept = () => rmSync(file(), { force: true })
