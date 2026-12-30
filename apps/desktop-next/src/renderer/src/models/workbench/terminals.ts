import { useEffect } from 'react'
import { knownSession, useHasMachine, useLists } from '../sessions/lists'
import { isPersonOnly } from '../sessions/personOnly'
import { QueryObserver, useQuery } from '@tanstack/react-query'
import type { Terminal, TerminalChange } from '@shared/nexus-kit/protocol/types'
import { queryClient } from '@/services/query'
import { bySession, kept } from '../kept'
import { limit, offers, openOwnTerminal, serverOf } from './server'
import { core } from '@/services/core'
import { inSession } from '../change'

// The terminals of a session, which its engine owns, and how this window groups the person's shells.

const key = (session: string) => ['workbench', session, 'terminals']

/** How often the list is read while something may start or end by itself, and while nothing does. */
const [SOON, SELDOM] = [3_000, 30_000]
/** So long after a turn began or ended it is still read soon: what the turn left behind can reach the list after it. */
const SETTLES = 10_000

/** Whether each session was at work, and when that last changed. Only of sessions whose terminals somebody reads. */
const turns = new Map<string, { works: boolean; since: number }>()
/** The agent works, or waits for work of its own and then goes on by itself. */
const works = (session: string) => {
  const row = knownSession(session)?.row
  return !!row && (row.busy || row.background?.waits === true)
}

export const terminalsQuery = (session: string) => ({
  queryKey: key(session),
  queryFn: async () => {
    const all: Terminal[] = []
    let cursor: string | undefined
    do {
      const page = await inSession(session, 'listTerminals', { cursor })
      all.push(...page.terminals)
      cursor = page.next ?? undefined
    } while (cursor)
    return all
  },
  staleTime: 0,
})

/** A server with `terminalList` says each change of the list itself. */
const pushes = (session: string) => offers(session, 'terminalList')

/** The server says the list and each change of it. Should it end the watch, the list is read as of any other server. */
function watch(session: string) {
  let stop: (() => void) | undefined
  const watched = core(serverOf(session)).watchTerminals(session, (item) => {
    if (item.kind === 'ended') return void (stop = poll(session))
    if (item.kind !== 'push') return
    const { reset, terminals = [], removed = [] } = item.push
    queryClient.setQueryData<Terminal[]>(key(session), (all) => {
      const next = reset ? [] : (all ?? []).filter(({ id }) => !removed.includes(id))
      for (const one of terminals) {
        const at = next.findIndex(({ id }) => id === one.id)
        if (at < 0) next.push(one)
        else next[at] = one
      }
      return next
    })
  })
  return () => {
    watched.end()
    stop?.()
  }
}

/**
 * For a server that says no change. A command that waits for the person must show at once, so the
 * list is read often while the agent works or a command runs, and at each start and end of a turn. A hidden window
 * reads it only while the agent works, and at once when it is back on screen (services/query.ts). One reader for all
 * who look: each would else count its own time.
 */
function poll(session: string) {
  turns.set(session, { works: works(session), since: -SETTLES })
  const options = () => ({
    ...terminalsQuery(session),
    refetchInterval: ({ state }: { state: { data?: Terminal[] } }) =>
      works(session) || state.data?.some((one) => isCommand(one) && isOpen(one)) || Date.now() - (turns.get(session)?.since ?? -SETTLES) < SETTLES ? SOON : SELDOM,
    refetchIntervalInBackground: works(session),
  })
  const observer = new QueryObserver(queryClient, options())
  const unsubscribe = observer.subscribe(() => {})
  const stop = useLists.subscribe(() => {
    const now = works(session)
    if (now === turns.get(session)?.works) return
    turns.set(session, { works: now, since: Date.now() })
    observer.setOptions(options())
    void readTerminals(session)
  })
  return () => {
    stop()
    unsubscribe()
    turns.delete(session)
  }
}

/** Keeps the list of `session` up to date for as long as somebody looks at it. */
const readers = new Map<string, { count: number; since: number; stop(): void }>()
export function followTerminals(session: string) {
  const held = readers.get(session)
  if (held) held.count++
  else readers.set(session, { count: 1, since: Date.now(), stop: pushes(session) ? watch(session) : poll(session) })
  return () => {
    const reader = readers.get(session)
    if (!reader || --reader.count > 0) return
    reader.stop()
    readers.delete(session)
  }
}

export function useTerminals(session: string, { enabled = true }: { enabled?: boolean } = {}) {
  const machine = useHasMachine(session)
  const pushed = machine && pushes(session)
  useEffect(() => (enabled && machine ? followTerminals(session) : undefined), [session, enabled, machine, pushed])
  return useQuery({ ...terminalsQuery(session), enabled: enabled && machine && !pushed })
}
/** The list is the one of now, not one kept from before. Where the server says it, nothing is fetched: what it said since
 *  somebody looks counts. */
export const isListed = (session: string, list: { data?: Terminal[]; isFetchedAfterMount: boolean; dataUpdatedAt: number }) =>
  !!list.data && (list.isFetchedAfterMount || (pushes(session) && list.dataUpdatedAt >= (readers.get(session)?.since ?? Infinity)))
export const readTerminals = (session: string) => queryClient.invalidateQueries({ queryKey: key(session) })

export const isOpen = (terminal: Terminal) => terminal.state === 'running' || terminal.state === 'starting' || terminal.state === 'awaitingUser'
/** Shells that the app opened for a command of its own (run.ts): no tab is made of them. */
export const ownRuns = new Set<string>()
/** The person's own shell: of a computer's engine it is a shared one that was hidden, with no command. */
export const isShell = (terminal: Terminal) => !terminal.record && !ownRuns.has(terminal.id) && (terminal.kind === 'shell' || (terminal.driver === 'person' && !terminal.command))
export const isCommand = (terminal: Terminal) => (terminal.kind === 'command' || !!terminal.record) && !isShell(terminal)
/** Its server gives the person terminals there. */
export const hasTerminals = (place: string) => offers(place, 'terminals') && !isPersonOnly(place)
export const terminalLimit = (session: string) => limit(session, 'terminals', 10)

// A shell starts as wide as its pane, which only the terminal can measure: one that is made narrower after its first
// prompt draws that prompt again, and the server keeps both.
type Size = { cols: number; rows: number }
let measure = async (): Promise<Size> => ({ cols: 80, rows: 24 })
export const sizeShellsWith = (by: typeof measure) => void (measure = by)

/** A new shell, or with `command` one command that ends with it. `shared`: the agent can read it. */
export async function openTerminal(session: string, { command, shared, ...size }: { command?: string; shared?: boolean } & Partial<Size> = {}) {
  const terminal = await openOwnTerminal(session, { command, shared, ...(await measure()), ...size })
  queryClient.setQueryData<Terminal[]>(key(session), (all) => [...(all ?? []), terminal])
  return terminal
}

export async function closeTerminal(session: string, terminal: string) {
  // Gone already, as when the background service was replaced on the way: it is closed.
  await inSession(session, 'closeTerminal', { terminal }).catch((error: { code?: string }) => {
    if (error.code !== 'terminal_not_found') throw error
  })
  queryClient.setQueryData<Terminal[]>(key(session), (all) => all?.filter((t) => t.id !== terminal))
  void readTerminals(session)
}

export async function changeTerminal(session: string, terminal: string, change: TerminalChange) {
  const answer = await inSession(session, 'changeTerminal', { terminal, change })
  // Finish a request in both views before the buttons become available again.
  if (change.kind === 'run' || change.kind === 'decline')
    queryClient.setQueryData<Terminal[]>(key(session), (all) => all?.map((one) => (one.id === terminal && one.state === 'awaitingUser' ? answer.terminal : one)))
  void readTerminals(session)
  return answer.terminal
}

// ---- The person's tabs of shells: each is one shell, or a few side by side.

export interface Group {
  id: string
  name?: string
  terminals: string[]
  direction: 'row' | 'column'
}
export interface Layout {
  groups: Group[]
  active?: string
}
export const MAX_SPLITS = 4
const EMPTY: Layout = { groups: [] }

export const useLayouts = kept<Layout>('terminals', { session: bySession })

export const useLayout = (session: string) => useLayouts((s) => s[session]) ?? EMPTY
export const setLayout = (session: string, change: (layout: Layout) => Layout) => useLayouts.put(session, change(useLayouts.getState()[session] ?? EMPTY))

/** The groups with the shells that exist: gone ones leave, unknown ones get a tab. */
export function reconcile({ groups, active }: Layout, shells: readonly string[]): Layout {
  const there = new Set(shells)
  const placed = new Set<string>()
  const kept = groups.flatMap((group) => {
    const terminals = group.terminals.filter((id) => there.has(id))
    terminals.forEach((id) => placed.add(id))
    return terminals.length ? [{ ...group, terminals }] : []
  })
  for (const id of shells) if (!placed.has(id)) kept.push({ id, terminals: [id], direction: 'row' })
  return { groups: kept, active: kept.some((g) => g.id === active) ? active : kept.at(-1)?.id }
}

export const groupName = (group: Group, at: number) => group.name ?? `Terminal ${at + 1}`

/** Sessions for which a new tab of shells is on its way. */
export const opening = new Set<string>()

export async function newGroup(session: string) {
  opening.add(session)
  const terminal = await openTerminal(session).finally(() => opening.delete(session))
  setLayout(session, (l) => ({ groups: [...l.groups.filter((g) => !g.terminals.includes(terminal.id)), { id: terminal.id, terminals: [terminal.id], direction: 'row' }], active: terminal.id }))
  return terminal
}

export async function split(session: string, group: string, direction: Group['direction']) {
  const terminal = await openTerminal(session)
  setLayout(session, (l) => ({
    active: group,
    groups: l.groups.filter((g) => g.id !== terminal.id).map((g) => (g.id === group ? { ...g, direction, terminals: [...g.terminals, terminal.id] } : g)),
  }))
  return terminal
}

/** One more shell beside those of the open tab. A tab that is full stays as it is; with no tab, the first one opens. */
export function splitShown(session: string): Promise<Terminal> | undefined {
  const shells = (queryClient.getQueryData<Terminal[]>(key(session)) ?? []).filter((one) => isShell(one) && isOpen(one)).map(({ id }) => id)
  const { groups, active } = reconcile(useLayouts.getState()[session] ?? EMPTY, shells)
  const open = groups.find(({ id }) => id === active)
  if (!open) return newGroup(session)
  // The tabs are not kept before the person changes them.
  setLayout(session, () => ({ groups, active }))
  return open.terminals.length < MAX_SPLITS ? split(session, open.id, 'row') : undefined
}
