import { useQuery } from '@tanstack/react-query'
import type { McpRun, McpServer, McpServerChange, McpServerInput } from '@shared/nexus-kit/protocol/types'
import { visible } from '@/lib/visible'
import { queryClient } from '@/services/query'
import { ask } from './change'
import { useOffered } from './engineSettings'

// The person's own MCP servers on this computer (the `mcpServers` feature). The background service keeps the list, and
// the values of its variables and headers in the computer's credential store: it never tells one. No change is pushed,
// so the list is read again each time a page shows it. An agent takes the list when it starts.

const KEY = ['mcp-servers']

export const useMcpServers = () => {
  const offered = !!useOffered('mcpServers')
  return useQuery({ queryKey: KEY, queryFn: () => ask('local', 'listMcpServers', {}), enabled: offered, staleTime: 0, refetchOnWindowFocus: 'always' })
}

export async function changeMcpServer(change: McpServerChange) {
  try {
    const saved = await ask('local', 'changeMcpServer', { change })
    await queryClient.cancelQueries({ queryKey: KEY })
    queryClient.setQueryData(KEY, saved)
    void queryClient.invalidateQueries({ queryKey: ['desktop-data'] })
  } catch (error) {
    // Without an answer it may be done, and a refusal can mean that another app changed the list.
    void queryClient.invalidateQueries({ queryKey: KEY })
    throw error
  }
}

/** The variables or headers with no value. The agent starts without them. */
export const missingOf = (server: Pick<McpServer, 'secrets'>) => server.secrets.filter(({ saved }) => !saved).map(({ name }) => name)

export interface Typed {
  name: string
  remote: boolean
  command: string
  /** One argument a line. */
  args: string
  url: string
  secrets: { name: string; value: string }[]
}

/** What to send for what was typed. An empty value keeps the saved one, so it is left out. */
export function serverOf({ name, remote, command, args, url, secrets }: Typed): McpServerInput {
  const lines = args.split('\n').map((line) => line.trim()).filter(Boolean)
  return {
    name: name.trim(),
    runs: remote ? { kind: 'url', url: url.trim() } : { kind: 'command', command: command.trim(), args: lines },
    secrets: secrets.filter((one) => one.name.trim()).map((one) => ({ name: one.name.trim(), ...(one.value && { value: one.value }) })),
  }
}

const word = (text: string) => (/^[\w@%+=:,./?&#~-]+$/.test(text) ? text : `'${visible(text).replace(/[\t\r\n]/g, (c) => `[U+000${c.charCodeAt(0).toString(16).toUpperCase()}]`).replaceAll("'", "'\\''")}'`)
/** Exactly what a server runs or connects to. An argument with a space in it is in quotes, and nothing in it is hidden. */
export const runsOf = (runs: McpRun) => (runs.kind === 'url' ? visible(runs.url) : [runs.command, ...(runs.args ?? [])].map(word).join(' '))

export interface Offered {
  /** What to add, under a name that is free. */
  server: McpServerInput
  /** The name it came with, when another server has it. */
  was?: string
  /** The server that does the same already. It is not added again. */
  same?: string
}

/** What adding `wanted` does to the servers there are: none of them is ever written over. */
export function offersOf(wanted: readonly McpServerInput[], have: readonly McpServer[]): Offered[] {
  const names = new Set(have.map(({ name }) => name.toLowerCase()))
  const there = new Map(have.map(({ name, runs }) => [runsOf(runs), name]))
  return wanted.map((server) => {
    const same = there.get(runsOf(server.runs))
    if (same) return { server, same }
    let { name } = server
    for (let n = 2; names.has(name.toLowerCase()); n++) name = `${server.name.slice(0, 60)}-${n}`
    names.add(name.toLowerCase())
    there.set(runsOf(server.runs), name)
    return { server: { ...server, name }, ...(name !== server.name && { was: server.name }) }
  })
}
