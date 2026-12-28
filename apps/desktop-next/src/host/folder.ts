import { stat } from 'node:fs/promises'
import type { FolderSettings, LocalAgent, MemorySharing } from '@shared/contract/local'

// A folder's trust and shared memory. The core protocol has no word for them, so the service is asked over version 1 of
// its protocol, which the same socket answers.

type Call = <T>(call: string, args: Record<string, unknown>) => Promise<T>

interface Found {
  hooks?: number
  allowed?: number
  mcpServers?: number
  other?: boolean
  extras?: number
  plugins?: number
}

/** What a folder's settings would turn on, in the desktop app's words (nexus-workbench claude_trust.rs). */
export function turnsOn(found: Found | undefined): string {
  if (!found) return ''
  const count = (n: number | undefined, one: string, many: string) => (n ? `${n} ${n === 1 ? one : many}` : '')
  return [
    count(found.hooks, 'hook', 'hooks'),
    count(found.allowed, 'pre-approved command', 'pre-approved commands'),
    count(found.mcpServers, 'MCP server', 'MCP servers'),
    count(found.plugins, 'plugin or custom tool', 'plugins or custom tools'),
    found.other ? 'other settings' : '',
    count(found.extras, 'skill, subagent or slash command', 'skills, subagents or slash commands'),
  ]
    .filter(Boolean)
    .join(', ')
}

export async function readFolder(call: Call, projectId: string): Promise<FolderSettings> {
  const [trust, memory] = await Promise.all([
    call<{ trusted?: boolean | null; found?: Found; opencode?: Found; muse?: Found }>('wb_project_claude_trust', { projectId }),
    call<MemorySharing>('wb_project_memory_sharing', { projectId }).catch(() => null),
  ])
  const found = Object.entries({ claude: turnsOn(trust.found), opencode: turnsOn(trust.opencode), muse: turnsOn(trust.muse) }).filter(([, words]) => words)
  return { trusted: trust.trusted ?? null, turnsOn: Object.fromEntries(found), memory }
}

/** The projects with their folders. Without the word the service also asks every agent for its models, which takes seconds, and an agent that hangs holds it up. */
const withFolders = (call: Call) => call<{ projects?: { id: string; path?: string }[] }>('wb_overview', { sessionsOnly: true })

/**
 * The folder of a project that is no longer on this disk, so that a start in it is refused before there is a session.
 * Undefined answer of the service, or a slow one: null, and the engine says what it finds.
 */
export async function goneFolder(call: Call, projectId: string, wait = 3000): Promise<string | null> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<null>((done) => (timer = setTimeout(done, wait, null)))
  const overview = await Promise.race([withFolders(call).catch(() => null), late])
  clearTimeout(timer)
  const path = overview?.projects?.find(({ id }) => id === projectId)?.path
  if (!path) return null
  return (await stat(path).then((found) => found.isDirectory(), () => false)) ? null : path
}

export async function projectFolders(call: Call): Promise<Record<string, string>> {
  const { projects } = await withFolders(call)
  return Object.fromEntries((projects ?? []).flatMap(({ id, path }) => (path ? [[id, path]] : [])))
}

/** Which coding agents this computer has (version 1 of the service's protocol: the core has no word for it). */
export async function localAgents(call: Call): Promise<LocalAgent[]> {
  const found = await call<{ agent: string; path?: string | null; version?: string | null }[]>('wb_agent_models', {})
  return found.map(({ agent, path, version }) => ({ agent, installed: !!path, version: version ?? null }))
}

/** The engine marks the matched words with these two control characters. */
// eslint-disable-next-line no-control-regex
const MARKS = /[\u0002\u0003]/g

export async function searchMessages(call: Call, query: string): Promise<{ session: string; seq: number; snippet: string }[]> {
  const hits = await call<{ threadId: string; seq: number; snippet: string }[]>('wb_search', { query })
  return hits.map(({ threadId, seq, snippet }) => ({ session: threadId, seq, snippet: snippet.replace(MARKS, '').replace(/\s+/g, ' ').trim() }))
}
