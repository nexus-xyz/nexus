import { useMemo } from 'react'
import { movedAt } from '@shared/view-models'
import { core, type CoreServerName } from '@/services/core'
import { useAccount } from '../account'
import { kept } from '../kept'
import { onScopeReset } from '../scope'
import { isListed, savedLinks, useLists } from './lists'
import { isStart } from './starts'

// The sidebar's last list, for when a server has not answered: offline, or still starting. Titles and project names
// only, one entry for each server (../kept.ts). Signing out removes it.

const MAX = 200
/** The list changes many times a minute while agents work. */
const EVERY = 2_000

export interface SavedRow {
  id: string
  title: string
  server: CoreServerName
  project?: string
  /** When the person last wrote in it, for one in a project. */
  at?: number
}
export interface Saved {
  sessions: SavedRow[]
  projects: { id: string; name: string; server: CoreServerName; group?: string }[]
}
const store = kept<Saved>('list', { stays: true })
/** When each server was last heard, by this computer's clock. A quiet list is as true as its last minute online. */
const heard = kept<number>('list-heard', { stays: true })
/** When the one of `servers` that was heard longest ago was heard. */
export const useHeard = (servers: readonly CoreServerName[]) => heard((all) => servers.reduce<number | undefined>((oldest, server) => (all[server] === undefined ? oldest : Math.min(all[server], oldest ?? Infinity)), undefined))

/** What New session showed last, of each server, for the first one of the next start (features/home/startWith.ts). Here, for
 *  this file is always there to hear a sign-out. */
export const savedStarts = kept<{ project: string; start: unknown }>('last-start', { stays: true })

export function useSaved(): Saved {
  const { local, cloud, nexus } = store()
  return useMemo(() => ({ sessions: [local, cloud, nexus].flatMap((one) => one?.sessions ?? []), projects: [local, cloud].flatMap((one) => one?.projects ?? []) }), [local, cloud, nexus])
}
export const useHasSaved = () => store((all) => !!(all.local?.sessions.length || all.cloud?.sessions.length || all.nexus?.sessions.length))

/** What is worth keeping of one server's list. */
export function savedOf(server: CoreServerName, { sessions, projects, joined }: Pick<ReturnType<typeof useLists.getState>, 'sessions' | 'projects'> & { joined?: ReturnType<typeof useLists.getState>['joined'] }): Saved {
  const mine = [...sessions.values()].filter((one) => one.server === server).map(({ row }) => row)
  const beside = new Set(mine.flatMap((row) => (row.details?.sideChats ?? []).map(({ id }) => id)))
  return {
    sessions: mine
      .filter((row) => !row.archived && !beside.has(row.id) && !isStart(row.id))
      .sort((a, b) => movedAt(b) - movedAt(a))
      .slice(0, MAX)
      .map((row) => ({ id: row.id, title: row.title, server, ...(row.project && { project: row.project, at: Date.parse(row.actedAt ?? row.createdAt) || 0 }) })),
    projects: projects.filter((one) => one.server === server).map(({ id, name }) => ({ id, name, server, ...(joined?.aliases.has(id) && { group: joined.aliases.get(id) }) })),
  }
}

export function startSaved() {
  const hear = () => {
    for (const server of ['local', 'cloud', 'nexus'] as const) if (useLists.getState().loaded[server] && core(server).status().kind === 'up') heard.put(server, Date.now())
  }
  setInterval(hear, 60_000)
  let timer: ReturnType<typeof setTimeout> | undefined
  const save = () => {
    timer = undefined
    const lists = useLists.getState()
    for (const server of ['local', 'cloud', 'nexus'] as const) {
      if (!isListed(lists, server) || (server === 'local' && lists.unsure)) continue
      const next = savedOf(server, lists)
      if (heard.getState()[server] === undefined) hear()
      if (JSON.stringify(next) !== JSON.stringify(store.getState()[server])) store.put(server, next)
    }
  }
  useLists.subscribe(() => void (timer ??= setTimeout(save, EVERY)))
  onScopeReset(() => {
    clearTimeout(timer)
    timer = undefined
  })
  // Heard before the stores change to the next person's.
  useAccount.subscribe(({ auth }, was) => {
    if (auth.status === 'signed-out' && was.auth.status === 'signed-in') {
      store.putAll({ local: undefined, cloud: undefined, nexus: undefined })
      savedLinks.put('cloud', undefined)
      savedStarts.putAll({ local: undefined, cloud: undefined })
      heard.putAll({ local: undefined, cloud: undefined, nexus: undefined })
    }
  })
}
