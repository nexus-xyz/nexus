import type { Feature } from '@shared/nexus-kit/protocol/types'
import { CallError } from '@shared/nexus-kit/protocol/client'
import { core, type CoreServerName } from '@/services/core'
import { platform } from '@/services/platform'
import { inSession } from '../change'
import { isProjectPlace } from './place'
import { hasMachine, knownSession } from '../sessions/lists'

// Calls about one session's folder and terminals.

export function serverOf(session: string): CoreServerName {
  if (isProjectPlace(session)) return 'local'
  const known = knownSession(session)
  if (!known) throw new Error('This session is no longer available.')
  return known.server
}

/** Whether the session's folder, terminals or agent do that. A project's folder can be looked into before its first session. */
export const offers = (session: string, feature: Feature) =>
  isProjectPlace(session) ? feature === 'workspace' && platform().has.localEngine : !!knownSession(session) && hasMachine(session) && !knownSession(session)!.row.customAgent && !!core(serverOf(session)).hello()?.features?.includes(feature)
export const limit = (session: string, name: 'fileBytes' | 'terminals' | 'terminalWriteBytes', usual: number) =>
  (knownSession(session) && core(serverOf(session)).hello()?.limits[name]) || usual

/** The server's code for why it refused, such as `file_changed`. */
export const codeOf = (error: unknown) => (error instanceof CallError ? error.code : undefined)

/** What went wrong, for the person: git's own words when there are some. */
export function sayError(error: unknown): string {
  if (error instanceof CallError) {
    const { output, conflicts } = error.error?.nexus ?? {}
    if (Array.isArray(conflicts) && conflicts.length) return `These files conflict: ${conflicts.join(', ')}`
    if (typeof output === 'string' && output.trim()) return output.trim()
  }
  return error instanceof Error ? error.message : String(error)
}

/** A terminal of the person's own. Where the engine opens only shared ones, a shell is hidden at once, before anything is typed. */
export async function openOwnTerminal(session: string, args: { command?: string; shared?: boolean; cols: number; rows: number }) {
  try {
    return (await inSession(session, 'openTerminal', { ...args })).terminal
  } catch (error) {
    if (args.shared || !(error instanceof CallError) || error.error?.param !== 'shared') throw error
  }
  const { terminal } = await inSession(session, 'openTerminal', { ...args, shared: true })
  if (args.command) return terminal
  try {
    return (await inSession(session, 'changeTerminal', { terminal: terminal.id, change: { kind: 'hide' } })).terminal
  } catch (error) {
    // No shell stays that the agent can read.
    await inSession(session, 'closeTerminal', { terminal: terminal.id }).catch(() => {})
    throw error
  }
}
