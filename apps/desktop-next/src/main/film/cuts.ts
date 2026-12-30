import type { FilmVersion } from '@shared/contract'
import { type FilmBuilt, isPart } from '@shared/film/messages'
import { log } from '../log'
import type { Film } from './film'
import type { Parts } from './parts'
import type { versions } from './versions'

type Versions = ReturnType<NonNullable<Parts['versions']>>
type Kept = Pick<ReturnType<typeof versions>, 'recover' | 'list' | 'keepVersion' | 'showVersion' | 'changes' | 'restore' | 'undoRestore'>

/** False: old versions play, and none can be put back. */
export const RESTORES: boolean = false
const LATE = 500

export function cutsOf(film: Film, store: Kept, restores = RESTORES): Versions {
  let composition: string | undefined
  let kept: string | undefined
  let asked = 0
  let late: NodeJS.Timeout | undefined
  const failed = (what: string) => (error: unknown) => log('warn', `video ${what}: ${(error as Error).message}`)
  const shown = (all: FilmVersion[]) => restores ? all : all.map((one) => one.can === 'restore' ? { ...one, can: 'play' as const } : one)

  async function refresh() {
    const id = film.built?.composition.id
    if (!id) return
    const list = shown(await store.list(id, { playbackOnly: !restores }))
    if (film.built?.composition.id === id) film.change({ versions: list })
  }
  async function save(built: FilmBuilt) {
    try {
      await store.keepVersion(built, film.assetsUsed(built.revision))
      kept = built.revision
    } finally {
      // The files can change during recovery. The earlier versions still play.
      await refresh()
    }
  }
  function live() {
    asked++
    film.showParts(null)
    film.change({ showing: null })
  }

  film.signal.addEventListener('abort', () => clearTimeout(late), { once: true })
  const ready = store.recover().then((paths) => {
    if (paths.length) film.change({ notice: `A restore was interrupted. Check ${paths.join(', ')}. Saved copies are in version history.` })
  }).catch(failed('recovery'))

  return {
    // The first picture of a film is the version from before any edit.
    async drawn(built) {
      if (composition === built.composition.id) {
        // A session that rested comes back with an empty list.
        if (!film.state.versions.length) await refresh().catch(failed('list'))
        return
      }
      composition = built.composition.id
      await ready
      if (film.built === built && !film.signal.aborted) await save(built).catch(failed('first version'))
    },
    // A sound far into the film is asked for long after its version was kept.
    used(revision) {
      if (revision !== kept) return
      clearTimeout(late)
      late = setTimeout(() => {
        const { built } = film
        if (built?.revision === revision && !film.signal.aborted) void save(built).catch(failed('asset'))
      }, LATE)
    },
    async keep() {
      await ready
      await film.settled(film.signal)
      const { built, state } = film
      // A film that does not work is no version. The files on the disk are the person's, and a restore keeps them anyway.
      if (!built || state.building || state.problem || film.signal.aborted) return
      await save(built).catch(failed('version'))
    },
    async show({ version }) {
      if (version === null) return live()
      const mine = ++asked
      const old = await store.showVersion(version).catch(failed('old version'))
      if (!old || mine !== asked || film.signal.aborted) return
      film.showParts(old.built, (path) => {
        if (!isPart(path)) return old.files.get(path) ?? null
        // A null part would let the protocol try the shared build cache.
        const part = old.parts.get(path)
        if (!part) throw new Error('This module is not in the video version.')
        return part
      })
      film.change({ showing: version })
    },
    changes: ({ version }) => restores ? store.changes(version) : [],
    async restore({ version, seen }) {
      if (!restores) return { done: false, text: 'Restoring a version is not available yet.' }
      const answer = await store.restore(version, seen)
      if (answer.done) live()
      await refresh().catch(failed('list'))
      return answer
    },
    async undo() {
      if (!restores) return { done: false, text: 'Restoring a version is not available yet.' }
      const id = film.built?.composition.id
      if (!id) return { done: false, text: 'Choose a film before undoing a restore.' }
      const answer = await store.undoRestore(id)
      if (answer.done) live()
      await refresh().catch(failed('list'))
      return answer
    },
  }
}
