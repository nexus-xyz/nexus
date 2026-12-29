import type { FolderSettings } from '@shared/contract/local'
import { notify } from '@/models/notices'
import { menusChanged } from '@/models/registry'
import { onScopeReset } from '@/models/scope'
import { useLists } from '@/models/sessions'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'

// The trust row of a project's menu, as the GPUI app has it (apps/desktop/src/workspace/project_trust_row.rs): a person
// can always trust a project whose sessions are refused with `project_untrusted`. The session card asks only when the
// folder's own settings would turn something on, so a folder without any, such as one that holds several repositories,
// never asks there, yet its sessions start nothing until it is trusted (crates/nexus-workbench/src/linked/caller_trust.rs).
//
// The engine keeps one answer per folder of this computer. A Gateway project in the sidebar stands for the folders the
// sidebar shows under it (`joined.aliases`): the row reads each one's answer, offers Trust while one of them is not
// trusted (never answered, or Don't trust), and writes to each. A folder whose answer is not known yet counts for
// nothing: the menu must not offer what it can't say is needed.

/** The folders of this computer whose sessions the menu of `project` speaks for. */
export function foldersOf(project: string): string[] {
  if (!platform().has.localEngine) return []
  const { projects, joined } = useLists.getState()
  const found = projects.find(({ id }) => id === project)
  if (found?.server === 'local') return [project]
  if (found?.server !== 'cloud') return []
  return [...joined.aliases].filter(([, to]) => to === project).map(([folder]) => folder)
}

/** Each folder's answer, as last read: true, false (Don't trust) or null (never answered). */
const answers = new Map<string, boolean | null>()
const reading = new Set<string>()
/** The folders whose answers `watchTrust` read, by id. */
let known = ''
onScopeReset(() => {
  answers.clear()
  reading.clear()
  known = ''
  resetCarry()
})

/** Keeps a folder's answer, or forgets it (undefined); a menu that is open draws again when that changes it. */
function answer(folder: string, trusted: boolean | null | undefined) {
  if (answers.get(folder) === trusted && answers.has(folder) === (trusted !== undefined)) return
  if (trusted === undefined) answers.delete(folder)
  else answers.set(folder, trusted)
  menusChanged()
  carrySoon()
}

// Trust carried to the cloud copies of a Gateway project (src/host/cloudTrust.ts), as the GPUI app does
// (apps/desktop/src/workspace/trust_carry.rs): a cloud machine clones the project with no answer, so its sessions start
// nothing until it has one. The person's answer for the project's folders here goes there, Trust only: Don't trust and
// no answer are never carried, and the machine keeps an answer it has.

/** Sessions whose machine took the answer, or has nothing to take. */
const carried = new Set<string>()
/** When each session was last tried, so that one whose machine sleeps is tried again only now and then. */
const tried = new Map<string, number>()
/** Moves when the person trusts again, so a check that began before settles nothing. */
let round = 0
let carrying = false
let carryTimer: ReturnType<typeof setTimeout> | undefined
/** Lists change often: one check for many changes. */
const CARRY_WAIT_MS = 3_000
/** A machine that slept or was out of reach is tried again after this. */
const AGAIN_MS = 120_000

function forgetCarried() {
  carried.clear()
  tried.clear()
  round++
}

/** Another person or organization: nothing carried counts, and no check waits. */
export function resetCarry() {
  forgetCarried()
  clearTimeout(carryTimer)
  carryTimer = undefined
}

/** Whether the cloud copies of `project` take Trust: a folder here answered Trust, and none answered Don't trust. */
export function carries(project: string): boolean {
  const said = foldersOf(project).flatMap((folder) => (answers.has(folder) ? [answers.get(folder)] : []))
  return said.includes(true) && !said.includes(false)
}

/** The cloud sessions of the Gateway projects that carry Trust, which are not settled or tried just now. */
export function sessionsToCarry(now = Date.now()): string[] {
  const { projects, sessions } = useLists.getState()
  const trusted = new Set(projects.filter(({ id, server }) => server === 'cloud' && carries(id)).map(({ id }) => id))
  if (!trusted.size) return []
  return [...sessions.values()].flatMap(({ row, server }) => (server === 'cloud' && row.project && trusted.has(row.project) && !carried.has(row.id) && now - (tried.get(row.id) ?? -Infinity) >= AGAIN_MS ? [row.id] : []))
}

/** Carries Trust to the machines of the sessions that wait for it. */
export async function carryToCloud(): Promise<void> {
  if (carrying || !platform().has.localEngine) return
  const sessions = sessionsToCarry()
  if (!sessions.length) return
  carrying = true
  const began = round
  const now = Date.now()
  for (const session of sessions) tried.set(session, now)
  try {
    const found = await call('project.carryTrust', { sessions })
    if (began === round) for (const [session, state] of Object.entries(found)) if (state === 'settled') carried.add(session)
  } catch {
    // Gateway out of reach: each is tried again later.
  } finally {
    carrying = false
  }
}

function carrySoon(wait = CARRY_WAIT_MS) {
  if (carryTimer) clearTimeout(carryTimer)
  carryTimer = setTimeout(() => {
    carryTimer = undefined
    void carryToCloud()
  }, wait)
}

function read(folder: string) {
  if (reading.has(folder)) return
  reading.add(folder)
  call('local.folder', { project: folder }).then(
    ({ trusted }) => answer(folder, trusted),
    () => answer(folder, undefined),
  ).finally(() => reading.delete(folder))
}

/** Reads the answers of every folder of this computer once its projects are listed, and again for one that comes. */
export function watchTrust() {
  // What the session card or Trust and memory read or wrote is the latest answer.
  queryClient.getQueryCache().subscribe(({ query }) => {
    const [key, folder] = query.queryKey as [unknown, unknown]
    const data = query.state.data as FolderSettings | undefined
    if (key === 'folder' && typeof folder === 'string' && data) answer(folder, data.trusted)
  })
  const look = ({ projects }: ReturnType<typeof useLists.getState>) => {
    if (!platform().has.localEngine) return
    carrySoon()
    const local = projects.filter(({ server, archived }) => server === 'local' && !archived).map(({ id }) => id)
    if (local.join() === known) return
    known = local.join()
    for (const folder of local) if (!answers.has(folder)) read(folder)
  }
  useLists.subscribe(look)
  look(useLists.getState())
}

/** Whether the menu of `project` offers Trust project. Each look reads the answers again, for the next one. */
export function needsTrust(project: string): boolean {
  const folders = foldersOf(project)
  const untrusted = folders.some((folder) => answers.has(folder) && answers.get(folder) !== true)
  for (const folder of folders) read(folder)
  return untrusted
}

/** Whether the menu of `project` offers Untrust project: each of its folders here answered Trust. */
export function allTrusted(project: string): boolean {
  const folders = foldersOf(project)
  return folders.length > 0 && folders.every((folder) => answers.get(folder) === true)
}

/**
 * Trust project, or Untrust project: writes the answer to each of the folders, as the session card's Trust project
 * and Trust and memory's switch do. Each folder, also one whose answer did not read: the menu speaks for all of them.
 */
export async function trustProject(project: string, trusted = true): Promise<void> {
  const folders = foldersOf(project)
  const failed: string[] = []
  await Promise.all(
    folders.map((folder) =>
      call('local.trustFolder', { project: folder, trusted }).then(
        () => answer(folder, trusted),
        (error: Error) => failed.push(error.message),
      ),
    ),
  )
  await Promise.all(folders.map((folder) => queryClient.invalidateQueries({ queryKey: ['folder', folder] })))
  if (trusted) {
    // Each cloud copy is checked again now: one may have been settled with nothing to carry.
    forgetCarried()
    carrySoon(0)
  }
  const what = trusted ? "Couldn't trust this project" : "Couldn't untrust this project"
  if (!folders.length) notify(what, { tone: 'error', description: 'None of its folders is on this computer.' })
  else if (failed.length) notify(what, { tone: 'error', description: failed[0] })
  else if (trusted) notify('Trusted. Sessions in this project can start other sessions, and agents use its own settings from your next message.', { tone: 'success' })
  else notify("Untrusted. Sessions in this project can't start other sessions, and agents use only your own settings there.", { tone: 'success' })
}
