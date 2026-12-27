import { useState } from 'react'
import type { SessionRow, StartIntent } from '@shared/nexus-kit/protocol/types'
import type { CoreServerName } from '@/services/core'
import { pickRepository } from '@/models/repositories'
import { kept } from '@/models/kept'
import { scopedStore, useScopeEpoch } from '@/models/scope'
import type { Saved, SavedRow, StartArgs } from '@/models/sessions'
import { makeWorkspace, useWorkspace } from '@/models/sessions/noProject'

/** What the next New session begins with: the project of the last one, and whether that was one with Nexus. */
const useBegins = kept<string | boolean>('new-session', { was: { project: 'home.project', nexus: 'home.nexus' } })
/** Stands for the project when the person picked "No project". */
export const NONE = 'none'
export const lastProject = () => (typeof useBegins.getState().project === 'string' ? (useBegins.getState().project as string) : '')
/** The next session with no project starts the same way as the last one. */
export const lastWithNexus = () => useBegins.getState().nexus === true
export const keepLastWithNexus = (yes: boolean) => useBegins.put('nexus', yes)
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
/** The next New session has no project: without this it would take the first one. */
export function startWithoutProject() {
  keepLast(NONE)
  usePicked.setState({ nexus: false })
  if (!useWorkspace.getState().id) void makeWorkspace()
}

/** The project of the session that the person last wrote in. An agent at work does not count, nor what is archived. */
export function lastWorkedIn(sessions: Iterable<{ row: Pick<SessionRow, 'project' | 'archived' | 'actedAt' | 'createdAt'> }>): string | undefined {
  let best: { project: string; at: number } | undefined
  for (const { row } of sessions) {
    const at = Date.parse(row.actedAt ?? row.createdAt)
    if (row.project && !row.archived && at > (best?.at ?? 0)) best = { project: row.project, at }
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

/** The project that New session opens with. One in `skipped` cannot start, so only the person picks it. `comes`: the one to wait for is not in the list yet. */
export function opensWith<P extends { id: string }>(projects: P[], { asked, last, before, recent, comes, skipped }: { asked?: string; last: string; before?: string; recent?: string; comes?: boolean; skipped: readonly string[] }): P | undefined {
  const named = (id: string | undefined) => projects.find((one) => one.id === id)
  const free = (id: string | undefined) => (id !== undefined && skipped.includes(id) ? undefined : named(id))
  if (asked && named(asked)) return named(asked)
  if (last === NONE) return undefined
  return free(asked ?? before ?? last) ?? (comes ? undefined : (free(last) ?? free(recent) ?? free(projects[0]?.id)))
}

/** What the person chose for the next session. The server fills in the rest: their habits, the project's, the rules. */
export type Intent = Partial<Pick<StartIntent, 'where' | 'agent' | 'provider' | 'model' | 'effort' | 'mode' | 'worktree' | 'base' | 'review'>> & {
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
export const usePicked = scopedStore<{ section?: string; cloud: boolean; nexus?: boolean }>(() => ({ cloud: false }), { early: true })

/** The next New session is with Nexus, the person's own agent. */
export function startWithNexus() {
  keepLast(NONE)
  usePicked.setState({ cloud: false, nexus: true })
}

/** The next New session runs in the cloud, with no project until one is picked. */
export function startInCloud() {
  keepLast(NONE)
  usePicked.setState({ cloud: true, nexus: false })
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
  useChosen.setState({ ...Object.fromEntries(Object.entries(picked).filter(([, value]) => value != null)), of: args.project ?? undefined }, true)
}

/** What a server takes: it knows no login of a plan. */
export const wishOf = ({ plan: _, own: __, account, ...wish }: Intent) => (account ? { ...wish, agent: account.agent, planAccount: account.id } : wish)
