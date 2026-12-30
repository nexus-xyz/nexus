import { replaceEqualDeep } from '@tanstack/react-query'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { nextWake, type RailModel, railOf, type Sidebar, type SidebarGroup, type SidebarInput } from '@shared/view-models'
import { now } from '@/services/core'
import { type Route, useNavigation } from '../navigation'
import { scopedStore } from '../scope'
import { namedSections, useArrangement } from './arrangement'
import { together } from './join'
import { held } from './hold'
import { isListed, useLists } from './lists'
import { filed, useWorkspace } from './noProject'
import { isStart } from './starts'

// The sidebar as it shows: the shared rules (src/shared/view-models) over the lists, the person's arrangement, the
// open session and the find field. A row that did not change stays the same object, so only changed rows draw again.

interface SidebarState {
  /** What the rail's Work list shows. */
  rail: RailModel
  loaded: boolean
  query: string
}

const withNexus = (row: SessionRow) => row.agent === 'nexus'
/** Every list of sessions, from the top: those under Nexus's row, then the sections and projects. */
export const listsOf = ({ apart, groups }: Sidebar): SidebarGroup[] => (apart ? [apart, ...groups] : groups)

const none = (): Sidebar => ({ groups: [], snoozed: [], settled: [], archived: [], needsYou: 0 })
export const useSidebar = scopedStore<SidebarState>(() => ({ rail: { work: none(), waiting: [], letters: {} }, loaded: false, query: '' }))
export const findSessions = (query: string) => useSidebar.setState({ query })

/** The pointer is over the list: nothing moves under it (./hold.ts). */
let holding = false
export function holdSidebar(on: boolean) {
  if (holding === on) return
  holding = on
  if (!on) schedule()
}

/** What the sidebar marks: also a start that is no session yet. */
const rowOf = (route: Route): string | undefined => (route.params as { session?: string }).session
/** The session on screen, whatever view shows it. One that only starts is none: there is nothing to do with it yet. */
export const sessionOf = (route: Route): string | undefined => {
  const id = rowOf(route)
  return isStart(id) ? undefined : id
}
export const useOpenSession = () => useNavigation((s) => sessionOf(s.route))

/** What the person decided about the order, to tell their changes from an agent's. */
function choices({ arrangement: a, sessions }: SidebarInput): string {
  const pinned = sessions.filter((row) => row.listing?.pinned).map((row) => row.id)
  return JSON.stringify([a.pinnedSessions, a.pinnedProjects, a.groupOrder, a.sessionOrder, a.sections.map(({ id }) => id), a.inSection, a.detached, pinned.sort()])
}
let chosen = ''

let waiting = false
let timer: ReturnType<typeof setTimeout> | undefined

function draw() {
  waiting = false
  const lists = useLists.getState()
  const { sessions, beside, joined: { aliases, visible: projects } } = lists
  const arrangement = together(useArrangement.getState(), aliases)
  // A start of this window is there at once, wherever its server is.
  const rows = [...sessions.values()].flatMap(({ row, server }) => (isListed(lists, server) || isStart(row.id) ? [row] : []))
  // A side chat shows beside its session and in no list, whatever a server sends.
  const side = new Set([...beside.keys(), ...rows.flatMap((row) => (row.details?.sideChats ?? []).map(({ id }) => id))])
  const workspace = useWorkspace.getState().id
  const input: SidebarInput = {
    sessions: rows.filter((row) => !side.has(row.id)).map((row) => {
      const project = row.project && aliases.get(row.project)
      return project ? { ...row, project } : filed(row, workspace)
    }),
    projects: projects.filter(({ id }) => id !== workspace),
    arrangement: { ...arrangement, sections: namedSections(arrangement.sections) },
    open: rowOf(useNavigation.getState().route),
    query: useSidebar.getState().query,
    now: now(),
    apart: withNexus,
  }
  const was = useSidebar.getState()
  // A search, a pin or a move is the person's own change: it moves rows at once.
  const chose = choices(input)
  const keep = holding && input.query === was.query && chose === chosen
  chosen = chose
  const fresh = railOf(input)
  const rail = replaceEqualDeep(was.rail, keep ? { ...fresh, work: held(was.rail.work, fresh.work) } : fresh)
  const all = isListed(lists, 'local') || isListed(lists, 'cloud')
  if (rail !== was.rail || all !== was.loaded) useSidebar.setState({ rail, loaded: all })
  clearTimeout(timer)
  const wake = nextWake(input)
  if (wake !== undefined) timer = setTimeout(schedule, Math.min(wake - input.now + 50, 2 ** 31 - 1))
}

/** Many changes in one go draw once. */
function schedule() {
  if (waiting) return
  waiting = true
  queueMicrotask(draw)
}

/** A snooze that ran out while the computer slept is over now: its timer did not count the sleep. */
export const wakeSidebar = () => schedule()

export function startSidebar() {
  useLists.subscribe(schedule)
  useWorkspace.subscribe(schedule)
  useArrangement.subscribe(schedule)
  useNavigation.subscribe(({ route }, was) => rowOf(route) !== rowOf(was.route) && schedule())
  useSidebar.subscribe(({ query }, was) => query !== was.query && schedule())
  schedule()
}
