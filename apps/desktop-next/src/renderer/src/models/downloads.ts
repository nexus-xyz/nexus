import type { ProjectClone } from '@shared/nexus-kit/protocol/types'
import { notify } from './notices'
import { ask } from './change'
import { useCopy } from './copies'
import { samePerson, scopedStore, onScopeReset } from './scope'
import { readProjects } from './sessions/lists'
import { core } from '@/services/core'

type State = { clone?: ProjectClone; error?: string; running: boolean }
export const useDownloads = scopedStore<Record<string, State>>(() => ({}))
const pending = new Map<string, Promise<string | undefined>>()
const stops = new Set<() => void>()
onScopeReset(() => {
  for (const stop of stops) stop()
  pending.clear()
})

export function download(project: string) {
  const prior = pending.get(project)
  if (prior) return prior
  const same = samePerson()
  const run = start(project, same).finally(() => { if (same()) pending.delete(project) })
  pending.set(project, run)
  return run
}

async function start(project: string, same: () => boolean) {
  const set = (state: State) => { if (same()) useDownloads.setState({ [project]: state }) }
  set({ running: true })
  try {
    const { clone } = await ask('local', 'cloneCloudProject', { cloud: project })
    if (!same()) return
    set({ running: true, clone })
    const end = clone.state === 'running' ? await new Promise<ProjectClone>((resolve, reject) => {
      const stop = () => {
        watch.end()
        stops.delete(cancel)
      }
      const cancel = () => { stop(); reject(new Error('Download interrupted.')) }
      const watch = core('local').watchProjects((item) => {
        if (item.kind === 'ended') return cancel()
        if (item.kind !== 'push') return
        const update = item.push.clones?.find(({ id }) => id === clone.id)
        if (!update) return
        if (update.state === 'running') set({ running: true, clone: update })
        else {
          stop()
          resolve(update)
        }
      })
      stops.add(cancel)
    }) : clone
    if (end.state !== 'done' || !end.project) throw new Error(end.error?.message || "Couldn't download the project.")
    await readProjects()
    if (!same()) return
    useCopy.put(project, end.project)
    if (end.setupError) notify("Downloaded the project, but setup failed", { tone: 'error', description: end.setupError.message, stays: true })
    set({ running: false, clone: end })
    return end.project
  } catch (error) {
    set({ running: false, error: error instanceof Error ? error.message : "Couldn't download the project." })
    return
  }
}
