import { randomUUID } from 'node:crypto'
import { join } from 'node:path'
import { cutsOf } from './cuts'
import type { Film } from './film'
import { FilmExports, sweepExports } from './export'
import { notePictures } from './notePictures'
import type { Parts, Tool } from './parts'
import { filmHome } from './project'
import { filmTool } from './tools'
import { versions } from './versions'
import { keyOf } from './allow'

// The person's button and the agent's tool share one export of a project.
const exporting = new WeakMap<Film, FilmExports>()
function exportsOf(film: Film) {
  const known = exporting.get(film)
  if (known) return known
  const made = new FilmExports({
    folder: film.folder,
    get built() { return film.built },
    assetsUsed: (revision) => film.assetsUsed(revision),
    get entry() { return film.built?.entry },
    current: () => !film.signal.aborted,
    changed: ({ id, state, part, file, text }) => film.change({ exporting: { id, state, part, file, text } }),
  })
  exporting.set(film, made)
  film.signal.addEventListener('abort', () => void made.close(), { once: true })
  return made
}

async function runTool(film: Film, { tool, args }: Tool, signal: AbortSignal): Promise<unknown> {
  // Choosing another film needs only the list. Its own build is checked below.
  const choosing = tool === 'video_open' && !!film.state.open && !!args && typeof args === 'object' && 'composition' in args
  if (!choosing && tool !== 'video_export_status' && !await film.settled(signal))
    return { error: 'Nexus could not check the film against the files on disk. Read video_problems and try again.' }
  return filmTool({
    state: () => film.state,
    folder: film.folder,
    // The session already opened the project the agent named.
    open: async (_, composition) => {
      if (!composition) return
      signal.throwIfAborted()
      if (composition !== film.state.open?.id) film.choose(composition)
      await film.settled(signal)
    },
    sheet: (...args) => {
      signal.throwIfAborted()
      return film.sheet(...args)
    },
    startExport: (composition, revision) => {
      signal.throwIfAborted()
      return exportsOf(film).startExport(composition, revision)
    },
    exportStatus: (id, cancel) => {
      signal.throwIfAborted()
      return exportsOf(film).exportStatus(id, cancel)
    },
  }, tool, args, signal)
}

export const work: Required<Pick<Parts, 'versions' | 'notePictures' | 'exports' | 'runTool'>> = {
  versions: (film) => cutsOf(film, versions({
    data: join(filmHome(), 'versions', keyOf(film.scope, '')), project: film.folder, cache: film.cache,
  })),
  notePictures: (film) => {
    const pictures = notePictures({
      data: join(filmHome(), 'notes'), project: film.folder, scope: film.scope ?? 'out', session: film.session,
      picture: film.picture,
    })
    return {
      keep: pictures.keepPicture,
      share: ({ notes }) => pictures.sharePictures(notes),
      drop: ({ notes }) => pictures.dropPictures(notes),
    }
  },
  exports: (film) => {
    void sweepExports(film.folder).catch(() => {})
    return {
      start: () => {
        const { built, state: preview } = film
        if (preview.exporting?.state === 'working') return
        const reason = preview.noExport || (preview.showing ? 'Return to the current film before exporting.' :
          preview.problem ? 'Fix the preview error before exporting.' : null)
        if (reason || !built || preview.building || preview.revision !== built.revision || preview.open?.id !== built.composition.id) {
          film.change({ exporting: {
            id: randomUUID(), state: 'failed', part: 0, file: '',
            text: reason ?? 'Wait for the current preview to load, then try again.',
          } })
          return
        }
        const { id, state, part, file, text } = exportsOf(film).startExport(built.composition.id, built.revision)
        if (state === 'failed') film.change({ exporting: { id, state, part, file, text } })
      },
      cancel: ({ id }) => void exportsOf(film).exportStatus(id, true),
    }
  },
  runTool,
}
