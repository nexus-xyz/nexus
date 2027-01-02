import type { AccountChanged, Org, Project, ProjectsChanged, SessionRow, SessionsChanged } from '@shared/nexus-kit/protocol/types'
import { fromRoom, roomSessions } from '@shared/channelSessions'
import { AccountList, SessionList } from '@shared/nexus-kit/protocol/session-store'
import type { Watch, WatchItem } from '@shared/nexus-kit/protocol/client'
import { replaceEqualDeep } from '@tanstack/react-query'
import { core, type CoreServerName, refusesOrg, type Status } from '@/services/core'
import { kept } from '../kept'
import { useCopy } from '../copies'
import { joinProjects } from './join'
import { call, platform } from '@/services/platform'
import { goesWithout } from '../account'
import { cloudIsOff, useCloudOff } from '../connection'
import { useShallow } from 'zustand/react/shallow'
import { onScopeReset, samePerson, scopedStore } from '../scope'
import { isProjectPlace } from '../workbench/place'
import { useWorkspace } from './noProject'
import { isOnItsWay, nameHere, rowOf, useStarts } from './starts'

// Every session and project the person can see, live, from every server: the engine, Gateway and the
// person's own agent. The engine's rows win over Gateway's copy of the same session.

export interface Known {
  row: SessionRow
  server: CoreServerName
}

interface Lists {
  sessions: ReadonlyMap<string, Known>
  /** Side chats: sessions that no list holds, with the session they are beside. */
  beside: ReadonlyMap<string, Known & { parent: string }>
  /** Sessions that no list holds and that a page looks into, such as a bot's one conversation: its tools reach them. */
  apart: ReadonlyMap<string, Known>
  projects: readonly (Project & { server: CoreServerName })[]
  joined: ReturnType<typeof joinProjects>
  orgs: readonly Org[]
  /** Whether a server's whole list arrived. Before that, empty does not mean "none". */
  loaded: Record<CoreServerName, boolean>
  /** The engine on this computer does not know yet whose its sign-in is: sessions of that person can be missing. */
  unsure: boolean
  /** The same for its projects. They come on their own, before the sessions or after them. */
  projectsIn: Record<CoreServerName, boolean>
  /** The server refused or ended the watch of its list: nothing more comes until the person asks again. */
  failed: Partial<Record<CoreServerName, boolean>>
}

export const useLists = scopedStore<Lists>(() => ({ sessions: new Map(), beside: new Map(), apart: new Map(), projects: [], joined: joinProjects([], []), orgs: [], loaded: { local: false, cloud: false, nexus: false }, unsure: false, projectsIn: { local: false, cloud: false, nexus: false }, failed: {} }))

interface Source {
  sessions: SessionList
  unsure: boolean
  projects: readonly Project[]
  /** They were read, or cannot be: there is nothing to wait for. */
  projectsIn: boolean
  watches: Watch[]
  stops: (() => void)[]
  /** The cloud's own list, with its projects. */
  account?: AccountList
}
const sources = new Map<CoreServerName, Source>()

const titled = new WeakMap<SessionRow, SessionRow>()
/** A session has no title until its first answer: every place shows the same words then. The same row, the same answer. */
function withTitle(row: SessionRow, words = 'New session'): SessionRow {
  if (row.title.trim()) return row
  const known = titled.get(row) ?? { ...row, title: nameHere(row.id) || words }
  titled.set(row, known)
  return known
}

/** One object for as long as its row is the same one, so a push of one session changes nothing for the others. */
const known = { local: new WeakMap<SessionRow, Known>(), cloud: new WeakMap<SessionRow, Known>(), nexus: new WeakMap<SessionRow, Known>() }
type Placed = WeakMap<Project, Project & { server: CoreServerName }>
const placed: Record<CoreServerName, Placed> = { local: new WeakMap(), cloud: new WeakMap(), nexus: new WeakMap() }
function once<K extends object, V>(made: WeakMap<K, V>, key: K, make: () => V): V {
  let value = made.get(key)
  if (value === undefined) made.set(key, (value = make()))
  return value
}
const sameItems = (a: Iterable<unknown>, b: Iterable<unknown>) => {
  const [one, two] = [[...a], [...b]]
  return one.length === two.length && one.every((item, at) => item === two[at])
}

const begun = new WeakMap<object, Known>()
/** These are told apart from the starts on their way. */
const named = new Set<string>()
/** A start is this session, which its server named. */
export function showNamed(session: string) {
  named.add(session)
  publish()
}

let frame: (() => void) | undefined
/** What the servers push goes out once a frame. A hidden window has no frames. */
function publishSoon() {
  if (frame) return
  if (typeof requestAnimationFrame === 'undefined' || document.hidden) {
    const timer = setTimeout(publish, 50)
    frame = () => clearTimeout(timer)
  } else {
    // After the frame and not in it: a whole list is drawn in one go, and then the browser's own work comes on top.
    let after: ReturnType<typeof setTimeout> | undefined
    const next = requestAnimationFrame(() => void (after = setTimeout(publish)))
    // The window can be hidden before the frame comes.
    const timer = setTimeout(publish, 250)
    frame = () => (cancelAnimationFrame(next), clearTimeout(after), clearTimeout(timer))
  }
}

/** Only the repository names and project ids, scoped like the saved sidebar. A failed refresh changes nothing. */
export const savedLinks = kept<Parameters<typeof joinProjects>[1]>('list-links', { stays: true })
let reading: Lists['projects'] | undefined
let generation = 0
export function refreshLinks() {
  readLinks(useLists.getState().projects)
}
function readLinks(projects: Lists['projects']) {
  const request = ++generation
  reading = projects
  if (cloudIsOff() || !projects.some((p) => p.server === 'cloud') || !projects.some((p) => p.server === 'local' && p.repositories?.length)) return
  void call('projects.all').then((shared) => {
    if (request !== generation || useLists.getState().projects !== projects) return
    const links = shared.map(({ id, repos }) => ({ id, repos: repos.map(({ name }) => ({ name })) }))
    savedLinks.put('cloud', links)
    useLists.setState({ joined: joinProjects(projects, links, useCopy.getState()) })
  }, () => {})
}

// A verified plan may already have a row from a Gateway that predates thread filtering.
let rooms = new Set<string>()
onScopeReset(() => rooms.clear())
export function keepInThread(session: string) {
  if (rooms.has(session)) return
  rooms.add(session)
  publish()
}

function publish() {
  frame?.()
  frame = undefined
  const was = useLists.getState()
  const sessions = new Map<string, Known>()
  const projects = new Map<string, Project & { server: CoreServerName }>()
  // Without an account there is no cloud, so nothing to wait for.
  const loaded = { local: false, cloud: goesWithout(), nexus: false }
  const projectsIn = { ...loaded }
  // An old window can already know a side chat before its cloud parent arrives.
  const cloud = sources.get('cloud')?.sessions.rows ?? []
  const side = [...was.beside.values()].filter(({ server }) => server === 'cloud')
  rooms = roomSessions(side.length ? [...cloud, ...side.map(({ row, parent }) => ({ ...row, parent }))] : cloud, rooms)
  const beside = side.some(({ row }) => rooms.has(row.id))
    ? new Map([...was.beside].filter(([id]) => !rooms.has(id))) : was.beside
  for (const server of ['nexus', 'cloud', 'local'] as const) {
    const source = sources.get(server)
    if (!source) continue
    // A Gateway without them has an empty list, not one to wait for.
    const none = server === 'cloud' && cloudIsOff() && !useCloudOff.getState().reads
    loaded[server] = source.sessions.loaded || none
    projectsIn[server] = source.projectsIn || none
    // One session has one row: that of its start, until the start is answered.
    for (const row of source.sessions.rows) {
      if (rooms.has(row.id)) continue
      if (was.sessions.has(row.id) || named.has(row.id) || !isOnItsWay(row, server)) sessions.set(row.id, once(known[server], row, () => ({ row: withTitle(row), server })))
    }
    for (const project of source.projects) projects.set(project.id, once(placed[server], project, () => ({ ...project, server })))
  }
  // Those that no server has named yet.
  for (const [id, one] of Object.entries(useStarts.getState())) if (one && !one.session && !rooms.has(id)) sessions.set(id, once(begun, one, () => ({ row: rowOf(id, one), server: one.server })))
  const list = sameItems(was.projects, projects.values()) ? was.projects : [...projects.values()]
  const changed = list !== was.projects || reading !== list
  useLists.setState({
    unsure: !!sources.get('local')?.unsure,
    beside,
    sessions: sameItems(was.sessions.values(), sessions.values()) ? was.sessions : sessions,
    projects: list,
    joined: changed ? joinProjects(list, cloudIsOff() ? [] : savedLinks.getState().cloud ?? [], useCopy.getState()) : was.joined,
    loaded: was.loaded.local === loaded.local && was.loaded.cloud === loaded.cloud && was.loaded.nexus === loaded.nexus ? was.loaded : loaded,
    projectsIn: was.projectsIn.local === projectsIn.local && was.projectsIn.cloud === projectsIn.cloud && was.projectsIn.nexus === projectsIn.nexus ? was.projectsIn : projectsIn,
  })
  if (changed) readLinks(list)
}

/** How long a connection may stay shut before its list counts as failed, in ms. */
const SETTLE = 4_000

function setFailed(server: CoreServerName, failed: boolean) {
  useLists.setState((state) => {
    if (!!state.failed[server] === failed) return state
    const next = { ...state.failed }
    if (failed) next[server] = true
    else delete next[server]
    return { failed: next }
  })
}

function start(server: CoreServerName) {
  const client = core(server)
  const source: Source = { sessions: new SessionList(), unsure: false, projects: [], projectsIn: false, watches: [], stops: [] }
  sources.set(server, source)
  // A connection that does not open may do so in a moment, as while the engine starts: only one that stays shut is a failure.
  let shut: ReturnType<typeof setTimeout> | undefined
  const look = (status: Status) => {
    if (status.kind === 'up' || refusesOrg(status) || source.sessions.loaded) shut = void clearTimeout(shut)
    else if (status.kind !== 'connecting') shut ??= setTimeout(() => !source.sessions.loaded && setFailed(server, true), SETTLE)
  }
  source.stops.push(client.statusChanges(look), () => clearTimeout(shut))
  source.watches.push(
    client.watchSessions({ details: true }, (item: WatchItem<SessionsChanged>) => {
      if (item.kind === 'ended') setFailed(server, true)
      else if (item.kind === 'started') source.sessions.watchAgain()
      else if (item.kind === 'push') {
        const was = source.unsure
        source.unsure = !!item.push.personUnknown
        const applied = source.sessions.apply(item.push)
        if (useLists.getState().failed[server]) setFailed(server, false)
        if (applied || was !== source.unsure) publishSoon()
      }
      if (item.kind === 'started' && server === 'local') void readProjects()
      // An engine from before the watch on projects: a session in an unknown one says there is a new one.
      if (item.kind === 'push' && server === 'local' && item.push.rows?.some((row) => row.project && !source.projects.some(({ id }) => id === row.project))) void readProjects()
    }),
  )
  // A project that another window, an agent or the command line added, renamed or took away.
  if (server === 'local')
    source.watches.push(
      client.watchProjects((item: WatchItem<ProjectsChanged>) => {
        if (item.kind !== 'push') return
        const { reset, projects = [], removed = [] } = item.push
        const known = new Set(source.projects.map(({ id }) => id))
        if (reset ? !source.projectsIn || projects.length !== known.size || projects.some(({ id }) => !known.has(id)) : projects.length || removed.length) void readProjects()
      }),
    )
  if (server === 'cloud') {
    const account = (source.account = new AccountList())
    source.watches.push(
      client.watchAccount((item: WatchItem<AccountChanged>) => {
        if (item.kind === 'started') account.watchAgain()
        const changed = item.kind === 'push' && account.apply(item.push)
        // A person with no projects has an empty list, which changes nothing that is shown.
        const first = !source.projectsIn && (account.loaded || item.kind === 'ended')
        if (first) source.projectsIn = true
        if (!changed) return void (first && publishSoon())
        source.projects = account.projects
        useLists.setState({ orgs: account.orgs })
        publishSoon()
      }),
    )
  }
}

/** The question for the engine's projects that is on its way, and the one that waits for its end. */
let asking: { source: Source; answer: Promise<void>; next?: Promise<void> } | undefined
/**
 * Asks the engine for its projects. Call it after a change to them. Each part of a long list of sessions calls it too, so
 * one question is on its way at a time. Who asks meanwhile shares one more after it: the first can be from before a change.
 */
export function readProjects(): Promise<void> {
  const source = sources.get('local')
  if (!source) return Promise.resolve()
  if (asking?.source === source) return (asking.next ??= asking.answer.then(readProjects))
  const one = { source, answer: askProjects(source).finally(() => void (asking === one && (asking = undefined))) }
  asking = one
  return one.answer
}
async function askProjects(source: Source) {
  // Offline: the next `started` asks again.
  const answer = await core('local').call('listProjects', {}).catch(() => undefined)
  if (sources.get('local') !== source || (!answer && source.projectsIn)) return
  source.projectsIn = true
  // The same ones stay the same objects, or each look at New session would work out the whole sidebar again.
  if (answer) source.projects = replaceEqualDeep(source.projects, answer.projects)
  publish()
}

/**
 * Asks the cloud for its projects. Call it after a change to them: Gateway looks for changes only every 30 seconds.
 * Without an answer, the watch brings them.
 */
export async function readCloudProjects() {
  const account = sources.get('cloud')?.account
  if (!account?.loaded) return
  const answer = await core('cloud').call('listProjects', {}).catch(() => undefined)
  const source = sources.get('cloud')
  if (!answer || source?.account !== account) return
  const there = new Set(answer.projects.map(({ id }) => id))
  if (!account.apply({ projects: answer.projects, removedProjects: account.projects.flatMap(({ id }) => (there.has(id) ? [] : [id])) })) return
  source.projects = account.projects
  publish()
}

function startLists() {
  for (const { watches, stops } of sources.values()) {
    for (const watch of watches) watch.end()
    for (const stop of stops) stop()
  }
  sources.clear()
  useLists.setState({ failed: {} })
  if (!goesWithout()) start('cloud')
  if (platform().has.nexus && !goesWithout()) start('nexus')
  if (platform().has.localEngine) start('local')
  // What is known already sends nothing again: a Gateway without chats, and the starts that this device keeps. Without
  // them the page of a start would think that it is over, until the first list came.
  publish()
}
/** "Try again" after a list that did not load. */
export const retryLists = () => startLists()
// Once it is known who is signed in, and again for each other person or organization.
onScopeReset(startLists)
useCloudOff.subscribe(() => {
  reading = undefined
  publish()
})
useStarts.subscribe(publish)
useCopy.subscribe((choices) => useLists.setState(({ projects }) => ({ joined: joinProjects(projects, cloudIsOff() ? [] : savedLinks.getState().cloud ?? [], choices) })))

/** Puts a row that a call answered in the list, before the watch brings it. */
export function takeRow(server: CoreServerName, row: SessionRow) {
  if (sources.get(server)?.sessions.apply({ rows: [row] })) publish()
}

/** Keeps a side chat known, so that it can be shown and written to. It stays out of the lists. */
export function takeBeside(server: CoreServerName, parent: string, row: SessionRow) {
  if (rooms.has(parent) || rooms.has(row.id) || (server === 'cloud' && fromRoom(row))) {
    keepInThread(row.id)
    return
  }
  useLists.setState(({ beside }) => ({ beside: new Map(beside).set(row.id, { row: withTitle(row, 'Side chat'), server, parent }) }))
}

/** Keeps a session known that no list holds, such as a bot's one conversation, so that the side pane and the terminals
 *  reach it. It stays out of the lists. A session the server does not give this person stays unknown. */
export async function knowApart(server: CoreServerName, session: string) {
  if (find(useLists.getState(), session)) return
  const same = samePerson()
  const row = await core(server).call('getSession', { session }).then(({ row }) => row, () => undefined)
  if (!row || !same() || find(useLists.getState(), session)) return
  useLists.setState(({ apart }) => ({ apart: new Map(apart).set(row.id, { row, server }) }))
}

export function forgetSession(session: string) {
  useLists.setState(({ beside }) => ({ beside: new Map([...beside].filter(([id]) => id !== session)) }))
}

/** Whether a server's sessions can be shown in their projects. Sessions that came first would all stand under "No project". */
export const isListed = ({ loaded, projectsIn }: Pick<Lists, 'loaded' | 'projectsIn'>, server: CoreServerName) => loaded[server] && (server === 'nexus' || projectsIn[server])

const find = (lists: ReturnType<typeof useLists.getState>, session: string): Known | undefined => lists.sessions.get(session) ?? lists.beside.get(session) ?? lists.apart.get(session)
export const knownSession = (session: string) => find(useLists.getState(), session)
/** A session with a folder and an agent that the server steers in full. Not a chat, and not one on an agent of the person's
 *  own: that one is read, written to, stopped, renamed and deleted, and any other call on it is refused. */
export const worksInFolder = (row: Pick<SessionRow, 'kind' | 'customAgent'> | undefined) => !!row && row.kind !== 'chat' && !row.customAgent
export const useSessionRow = (session: string | undefined) => useLists((s) => (session ? find(s, session)?.row : undefined))
const hasOne = (lists: ReturnType<typeof useLists.getState>, session: string) => find(lists, session)?.row.kind !== 'chat'
/** Whether the session has a machine: a folder, terminals, and an agent that a fork or a subsession starts from. The server
 *  says it with the row. One that it calls a chat has none, and refuses all of that (Gateway, `Folder::find`). When the
 *  row changes, so does what the page offers. */
export const hasMachine = (session: string) => hasOne(useLists.getState(), session)
export const useHasMachine = (session: string | undefined) => useLists((s) => !session || hasOne(s, session))
export const useServerOf = (session: string) => useLists((s) => (isProjectPlace(session) ? 'local' : find(s, session)?.server))
/** Whether it is a cloud session that this app can only read now (src/shared/cloud-read). */
export const isReadOnly = (session: string) => useCloudOff.getState().reads && knownSession(session)?.server === 'cloud'
export function useReadOnly(session: string): boolean {
  const cloud = useServerOf(session) === 'cloud'
  return useCloudOff((s) => s.reads) && cloud
}
/** Whether it is a side chat: it only reads, and nothing starts from it. */
export const useIsSideChat = (session: string | undefined) => useLists((s) => !!session && s.beside.has(session))

const below = new WeakMap<Lists['sessions'], Map<string, SessionRow[]>>()
/** The sessions under `session` at any depth, itself first when it is known, and with `up` those above it. */
export function familyOf(sessions: Lists['sessions'], session: string, up = false): SessionRow[] {
  const children = once(below, sessions, () => {
    const made = new Map<string, SessionRow[]>()
    for (const { row } of sessions.values()) if (row.parent) made.set(row.parent, [...(made.get(row.parent) ?? []), row])
    return made
  })
  const found = new Set<SessionRow>()
  const own = sessions.get(session)?.row
  if (own) found.add(own)
  for (const row of children.get(session) ?? []) found.add(row)
  for (const row of found) if (row !== own) for (const child of children.get(row.id) ?? []) found.add(child)
  for (let at = own; up && at?.parent; ) {
    at = sessions.get(at.parent)?.row
    if (!at || found.has(at)) break
    found.add(at)
  }
  return [...found]
}
/** A session's own family. It stays the same list while other sessions change. */
export const useFamily = (session: string, up = false) => useLists(useShallow((s) => familyOf(s.sessions, session, up)))
export function useProject(project: string | null | undefined) {
  // The empty workspace is a folder to the engine, and no project to the person.
  const workspace = useWorkspace((s) => s.id)
  return useLists((s) => (project && project !== workspace ? s.projects.find(({ id }) => id === project) : undefined))
}
