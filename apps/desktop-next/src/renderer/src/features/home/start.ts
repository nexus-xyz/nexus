import { useState } from 'react'
import type { SessionRow, StartIntent } from '@shared/nexus-kit/protocol/types'
import type { CoreServerName } from '@/services/core'
import { pickRepository } from '@/models/repositories'
import { kept } from '@/models/kept'
import { scopedStore, useScopeEpoch } from '@/models/scope'
import { scopeKey } from '@/models/account'
import type { Saved, SavedRow, StartArgs } from '@/models/sessions'
import { forget, readJson, writeJson } from '@/services/persist'
import { site } from '@/services/site'

/** What the next New session begins with: the project of the last one. */
const useBegins = kept<string>('new-session', { was: { project: 'home.project' } })
/** Stands for the project when the person picked "No project". */
export const NONE = 'none'
export const lastProject = () => useBegins.getState().project ?? shownBefore()?.id ?? ''

type Shown = Saved['projects'][number]
/** The website's document says whose page it is, long before the server does. So the project that New session showed them
 *  last can stand there from the first frame. A sign-out forgets it (services/forgetPerson.ts). */
const SHOWN = 'shown-project'
const whose = site && JSON.stringify([site.person, site.org])
const shownBefore = () => {
  if (!whose || scopeKey() !== undefined) return undefined
  const kept = readJson<{ whose: string; project: Shown } | null>(SHOWN, null)
  return kept?.whose === whose ? kept.project : undefined
}
/** Undefined: it shows none. */
export function keepShown(project: Shown | undefined) {
  if (!whose || scopeKey() === undefined) return
  if (project) writeJson(SHOWN, { whose, project: { id: project.id, name: project.name, server: project.server } })
  else forget(SHOWN)
}
/** The lists of the last run. Until the server says who it is, only the project that was shown. */
export function savedNow(saved: Saved): Saved {
  const shown = shownBefore()
  return shown ? { sessions: [], projects: [shown] } : saved
}
/** As it was when the page opened: another window's session does not move this page. It is read again once the app knows who it is. */
export function useLastProject(): [string, (project: string) => void] {
  const epoch = useScopeEpoch()
  const [{ of, last }, set] = useState(() => ({ of: epoch, last: lastProject() }))
  if (of !== epoch) set({ of: epoch, last: lastProject() })
  return [of === epoch ? last : lastProject(), (project) => set({ of: epoch, last: project })]
}
/** The next New session is in this project, or with none. */
export function keepLast(project: string) {
  useBegins.put('project', project)
  pickRepository(undefined)
}
/** The project of the session that the person last wrote in. An agent at work does not count, nor what is archived. */
export function lastWorkedIn(sessions: Iterable<{ row: Pick<SessionRow, 'project' | 'archived' | 'actedAt' | 'createdAt'> }>, saved?: string): string | undefined {
  let best: { project: string; at: number } | undefined
  for (const { row } of sessions) {
    const at = Date.parse(row.actedAt ?? row.createdAt)
    // Local and cloud can answer in either order. Keep the project already shown on a tie.
    if (row.project && !row.archived && (at > (best?.at ?? 0) || (at === best?.at && row.project === saved))) best = { project: row.project, at }
  }
  return best?.project
}

/** The same choice from the lists of the last run, before the servers say theirs. Undefined: they do not tell. */
export function savedProject({ sessions, projects }: Saved, asked: string | undefined, last: string) {
  const named = (id: string | undefined) => projects.find((one) => one.id === id)
  if (asked) return named(asked)
  if (last === NONE) return undefined
  const recent = sessions.reduce<SavedRow | undefined>((best, one) => (one.project && (one.at ?? 0) > (best?.at ?? 0) ? one : best), undefined)
  return named(last) ?? named(recent?.project)
}

/** What New session knows of the lists. They come one after the other, in any order, and one can be late. */
export interface Lists<P extends { id: string } = { id: string }> {
  projects: P[]
  /** Of the address. */
  asked?: string
  /** Picked last on this device: a project, NONE, or nothing. */
  last: string
  /** The project of `savedProject`, while the lists still load. */
  before?: string
  /** Where they worked last, by the lists as they were when all of them were in, or given up. */
  recent?: string
  loading: boolean
  /** None was given up. */
  whole: boolean
}

/** The project that New session opens with. `comes`: it is still to come, so no other stands in its place meanwhile. That
 *  holds with none picked before too: the first list's project is not yet the one they worked in last.
 *  `unsure`: a send now could start elsewhere than when the lists are in. */
export function opensWith<P extends { id: string }>({ projects, asked, last, before, recent, loading }: Omit<Lists<P>, 'whole'>): { project?: P; comes: boolean; unsure: boolean } {
  const named = (id: string | undefined) => projects.find((one) => one.id === id)
  const comes = loading && (!!asked || (last === '' ? recent === undefined : last !== NONE))
  const none = !asked && last === NONE
  const project = none ? undefined : named(asked ?? before ?? last) ?? (comes ? undefined : (named(last) ?? named(recent) ?? projects[0]))
  return { project, comes, unsure: loading && !none && (last === '' && !asked ? !project : project?.id !== (asked ?? last)) }
}

/** What becomes of a message that was sent before the lists were in, and `now`, the project that would take it. It goes
 *  where they saw it go. When New session showed none yet, it goes to the one they mean without saying it: that of the
 *  address, the last one (or "No project"), the one they worked in last, or the only one. `asks`: they press Send again. */
export function waiting(shown: string | undefined, now: string | undefined, { projects, asked, last, recent, loading, whole }: Lists): 'waits' | 'goes' | 'asks' {
  const all = whole && !loading
  if (shown !== undefined) return shown === now ? 'goes' : all ? 'asks' : 'waits'
  if (!asked && last === NONE) return now === undefined ? 'goes' : 'asks'
  if (asked || last) return now === (asked ?? last) ? 'goes' : all ? 'asks' : 'waits'
  // Where they worked last is a guess until all lists are in.
  if (!all) return 'waits'
  const there = projects.find(({ id }) => id === recent)?.id
  return now === (there ?? (projects.length === 1 ? projects[0]!.id : undefined)) ? 'goes' : 'asks'
}

/** What the person chose for the next session. The server fills in the rest: their habits, the project's, the rules. */
export type Intent = Partial<Pick<StartIntent, 'where' | 'agent' | 'provider' | 'model' | 'effort' | 'mode' | 'worktree' | 'base' | 'review' | 'incognito'>> & {
  /** In the cloud: the person's login that pays (`pln_…`). Null: Nexus does, whatever is usual. */
  plan?: string | null
  /** On this computer: the plan account that pays for this one start, by the engine's id. Two agents can have the same id. */
  account?: { agent: string; id: string }
  /** An agent of the person's own, on this computer: a program that they approved. It takes a message and a folder, nothing else. */
  own?: { id: string; name: string }
}
/** The choices on the home screen now. A link fills them in from outside (features/links). */
/** `of`: the project the choices were made under. A writer from outside replaces the whole, and so leaves it out. */
export const useChosen = scopedStore<Intent & { of?: string }>(() => ({}), { early: true })
/** The rest of what was picked. Both stay while the person looks elsewhere, as the typed words do, until the session starts. */
export const usePicked = scopedStore<{ section?: string; cloud: boolean }>(() => ({ cloud: false }), { early: true })

/** The next New session runs in the cloud, with no project until one is picked. */
export function startInCloud() {
  keepLast(NONE)
  usePicked.setState({ cloud: true })
}

/** The choices that count for `project`: another project has its own branches, models and places. */
export const choicesFor = ({ of, ...chosen }: Intent & { of?: string }, project: string | undefined): Intent => (of !== undefined && of !== project ? {} : chosen)

/** `chosen` with `change`. Another agent has its own model, effort, modes and accounts, so the old one's do not go along. */
export function changed(chosen: Intent, change: Intent): Intent {
  const next = { ...chosen, ...change }
  // Another agent, or another place, is not that one.
  if (!change.own && (change.agent || change.model || change.where || change.review)) delete next.own
  // Another place has other accounts that can pay.
  if (change.where && change.where.kind !== chosen.where?.kind) for (const key of ['provider', 'plan', 'account'] as const) if (!(key in change)) delete next[key]
  if (change.agent) for (const key of ['model', 'effort', 'mode', 'plan', 'account'] as const) if (change[key] === undefined) delete next[key]
  return next
}

/** The project of this computer whose folder holds one of `repos`. An engine that does not tell its repositories has none. */
export const folderFor = <T extends { server: CoreServerName; repositories?: string[] }>(repos: readonly { name: string }[], projects: readonly T[]): T | undefined => {
  const names = new Set(repos.map(({ name }) => `github.com/${name}`.toLowerCase()))
  return projects.find(({ server, repositories = [] }) => server === 'local' && repositories.some((one) => names.has(one.toLowerCase())))
}

/** A session started, or the person picked another project: the next one starts from the usual choices. */
export function forgetChoices(keep?: { section?: string }) {
  useChosen.setState({}, true)
  usePicked.setState({ cloud: false, section: keep?.section }, true)
}
/** New session shows what it was started with, so the next send says the same. */
export function chooseAs({ by, args }: StartArgs) {
  const picked = by === 'plan' ? { agent: args.agent, model: args.model, effort: args.effort, mode: args.mode, plan: args.login } : { agent: args.agent, model: args.model, effort: args.effort, mode: args.mode, where: args.where, provider: args.provider }
  useChosen.setState({ ...Object.fromEntries(Object.entries(picked).filter(([, value]) => value != null)), of: args.project || undefined }, true)
}

/** What a server takes: it knows no login of a plan. */
export const wishOf = ({ plan: _, own: __, account, ...wish }: Intent) => (account ? { ...wish, agent: account.agent, planAccount: account.id } : wish)
