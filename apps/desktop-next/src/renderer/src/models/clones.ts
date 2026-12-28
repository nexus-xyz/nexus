import type { Watch } from '@shared/nexus-kit/protocol/client'
import type { ProjectClone } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { ask } from './change'
import { navigate } from './navigation'
import { notify } from './notices'
import { onScopeReset, scopedStore } from './scope'
import { readProjects } from './sessions/lists'

// Repositories that the engine clones to this computer. It goes on with the dialog closed; then a notice says how it ended.

const useStore = scopedStore<{ clones: readonly ProjectClone[] }>(() => ({ clones: [] }))
/** Those whose dialog is open: it says itself how they end. */
const shown = new Set<string>()
let watch: Watch | undefined

/** An older engine has no clone, and does not tell which repositories a project holds. */
export const canClone = () => !!core('local').hello()?.features?.includes('projects')

const lastName = (source: string) => source.replace(/[/\\]+$/, '').replace(/\.git$/, '').split(/[/:\\]/).at(-1) || source

function take(news: readonly ProjectClone[]) {
  const { clones } = useStore.getState()
  for (const one of news) {
    // One that ended before this window looked is old news.
    if (one.state === 'running' || clones.find(({ id }) => id === one.id)?.state !== 'running') continue
    if (one.state === 'done') void readProjects()
    if (shown.has(one.id)) continue
    if (one.state === 'done') notify(`${lastName(one.source)} is cloned`, { tone: 'success', ...(one.project && { action: { label: 'Open', run: () => navigate('home', { project: one.project! }) } }) })
    else notify(`Couldn't clone ${lastName(one.source)}`, { tone: 'error', description: one.error?.message, stays: true })
  }
  useStore.setState({ clones: [...clones.filter(({ id }) => !news.some((one) => one.id === id)), ...news] })
}

function look() {
  if (watch || !canClone()) return
  watch = core('local').watchProjects((item) => {
    if (item.kind === 'push' && item.push.clones?.length) take(item.push.clones)
    if (item.kind === 'ended') watch = undefined
  })
}
onScopeReset(() => {
  watch?.end()
  watch = undefined
})

/** Starts it, and answers its id. `into`: the folder that gets the clone's own folder. Absent: the home folder. */
export async function cloneRepository(source: string, into?: string): Promise<string> {
  look()
  const { clone } = await ask('local', 'cloneProject', { source, ...(into && { into }) })
  // A push may have brought it already, and further.
  if (!useStore.getState().clones.some(({ id }) => id === clone.id)) take([clone])
  return clone.id
}
export const useClone = (id: string | undefined) => useStore((s) => s.clones.find((one) => one.id === id))
/** The dialog of a clone is open, until the answer is called. */
export function showClone(id: string): () => void {
  shown.add(id)
  return () => void shown.delete(id)
}
