import { constants } from 'node:fs'
import { open, type FileHandle } from 'node:fs/promises'
import type { FilmApi, FilmVersion } from '@shared/contract'
import { type Build, playable } from './versionsParts'
import { blob, content, equal, inside, rootOf } from './versionsFiles'
import { recover } from './versionsRecovery'
import { restore, review } from './versionsRestore'
import { assetPaths, deletions } from './versionsSources'
import { collect, keep, list, type Store, storage } from './versionsStore'

interface Folders {
  /** A private directory for this account. Never a worker cache or a project folder. */
  data: string
  project: string
  cache: string
}

type Answer = FilmApi['app.film.restore']['result']
const changed: Answer = { done: false, text: 'Video files changed. Review the changes again.' }
const done: Answer = { done: true, text: null }

// Darwin's O_EXLOCK is advisory and dies with the process. Two app builds
// can have different history folders but still edit the same project.
const exclusive = 0x20

// One writer across all views and compositions of the same worktree in main.
const busy = new Map<string, Promise<void>>()
async function run<T>(folders: Folders, work: (store: Store) => Promise<T>, readOnly = false) {
  const root = await rootOf(folders.project)
  const prior = busy.get(root)
  let release!: () => void
  const turn = new Promise<void>((resolve) => { release = resolve })
  busy.set(root, turn)
  let lock: FileHandle | undefined
  try {
    await prior
    if (process.platform === 'darwin') {
      try {
        lock = await open(root, constants.O_RDONLY | constants.O_DIRECTORY | constants.O_NOFOLLOW | constants.O_NONBLOCK | exclusive)
      } catch (error) {
        if (!readOnly) throw error
        return await work(await storage(folders.data, root))
      }
    }
    const store = await storage(folders.data, root)
    try {
      await recover(store)
    } catch (error) {
      // A full data volume can delay the journal write. The published versions still play.
      if (!readOnly) throw error
      return await work(await storage(folders.data, root))
    }
    return await work(store)
  } finally {
    await lock?.close().catch(() => {})
    if (busy.get(root) === turn) busy.delete(root)
    release()
  }
}

function cut({ index }: Store, id: string) {
  const one = index.cuts.find(({ version }) => version.id === id)
  if (!one) throw new Error('This video version is no longer available.')
  return one
}

async function playback(store: Store, id: string) {
  const saved = cut(store, id)
  if (!saved.built || saved.version.can === 'nothing' || !await playable(store.blobs, saved)) throw new Error('This version has no playable build.')
  const assets = new Set(assetPaths(saved))
  const paths = (all: typeof saved.files) => new Map(all.map(({ path, hash }) => [path, blob(store.blobs, hash)]))
  return { built: saved.built, parts: paths(saved.parts), files: paths(saved.files.filter(({ path }) => assets.has(path))) }
}

async function attempt(folders: Folders, work: (store: Store) => Promise<Answer>): Promise<Answer> {
  try {
    return await run(folders, work)
  } catch {
    return { done: false, text: "Couldn't restore the video. Check the files and free disk space, then try again." }
  }
}

/** Keep one instance per window and project. A confirmation belongs to the window that read the list. */
export function versions(folders: Folders) {
  let selected: string | undefined
  let seen: string | undefined
  return {
    /** Call on open. Automatic recovery also keeps the paths until the window asks for them. */
    recover: () => run(folders, async (store) => {
      await collect(store)
      const paths = store.index.conflicts ?? []
      if (paths.length) {
        delete store.index.conflicts
        await store.write()
      }
      return paths
    }),
    list(composition: string, options?: { playbackOnly: boolean }): Promise<FilmVersion[]> {
      selected = composition
      return run(folders, (store) => list(store, composition, options?.playbackOnly), true)
    },
    keepVersion(built: Build, assets: string[] = []) {
      const snapshot = structuredClone({ built, assets })
      return run(folders, async (store) => {
        const version = await keep(store, folders.cache, snapshot.built, snapshot.assets)
        await collect(store)
        return version
      })
    },
    showVersion: (id: string) => run(folders, (store) => playback(store, id), true),
    files: (id: string): Promise<ReadonlyMap<string, string>> => run(folders, async (store) => {
      const { parts, files } = await playback(store, id)
      return new Map([...parts, ...files])
    }, true),
    changes(id: string) {
      return run(folders, async (store) => {
        seen = undefined
        const result = await review(store, cut(store, id))
        selected = result.plan.composition
        seen = result.stamp
        return result.changes
      })
    },
    restore(id: string, paths: string[]) {
      const stamp = seen
      seen = undefined
      return attempt(folders, async (store) => {
        const result = await review(store, cut(store, id))
        const names = new Set(paths)
        if (result.stamp !== stamp || names.size !== paths.length || names.size !== result.changes.length || result.changes.some(({ path }) => !names.has(path))) return changed
        await restore(store, result.plan, false, result.wanted)
        return done
      })
    },
    undoRestore(composition = selected) {
      seen = undefined
      return attempt(folders, async (store) => {
        const { undos } = store.index
        const id = composition ?? (new Set(undos.map((plan) => plan.composition)).size === 1 ? undos[0]?.composition : undefined)
        const at = undos.findLastIndex((plan) => plan.composition === id)
        const plan = undos[at]
        if (!plan) return { done: false, text: 'There is no video restore to undo.' }
        const allowed = await deletions(store, plan.composition)
        const kept = plan.edits.filter(({ path, after }) => !after && !allowed.has(path))
        const edits = plan.edits.filter(({ path, after }) => after || allowed.has(path))
        for (const { path, before } of edits) {
          if (equal(before, await content(await inside(store.root, path)))) continue
          // The pre-restore snapshot remains in history. An obsolete inverse must not hide older ones.
          undos.splice(at, 1)
          await store.write()
          return { done: false, text: `${path} changed after the restore. Nothing was changed.` }
        }
        await restore(store, { ...plan, edits }, true)
        return kept.length ? { done: true, text: 'Kept assets and shared files. ' + kept.map(({ path }) => path).join(', ') } : done
      })
    },
  }
}
