import type { FolderSettings } from '@shared/contract/local'
import { notify } from '@/models/notices'
import { onScopeReset } from '@/models/scope'
import { useLists } from '@/models/sessions'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import { answer, answers, foldersOf, read, whenAnswered } from './trust'

// What the project menu's trust row does (trust.ts has what it reads): Trust project and Untrust project, the watch that
// reads each folder's answer, and the answer carried to the cloud. A part of its own, loaded when the app is idle.

/** The folders whose answers `watchTrust` read, by id. */
let known = ''
onScopeReset(() => {
  known = ''
  resetCarry()
})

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
whenAnswered(carrySoon)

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
