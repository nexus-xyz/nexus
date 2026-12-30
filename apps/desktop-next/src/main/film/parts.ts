import type { FilmApi, FilmProject } from '@shared/contract'
import type { HostToMain } from '@shared/ipc'
import type { FilmBuilt } from '@shared/film/messages'
import type { Film } from './film'
import { work } from './work'

type Call<K extends keyof FilmApi> = (params: FilmApi[K]['params']) => Promise<FilmApi[K]['result']> | FilmApi[K]['result']
export type Tool = Extract<HostToMain, { kind: 'tool' }>

export interface Parts {
  findProjects(folder: string): Promise<FilmProject[]>
  versions?(film: Film): {
    /** A build is really on screen. */
    drawn(built: FilmBuilt): Promise<void>
    /** The film asked for one more of its files. */
    used(revision: string): void
    keep: Call<'app.film.keepVersion'>
    show: Call<'app.film.showVersion'>
    changes: Call<'app.film.changes'>
    restore: Call<'app.film.restore'>
    undo: Call<'app.film.undoRestore'>
  }
  notePictures?(film: Film): {
    keep: Call<'app.film.keepPicture'>
    share: Call<'app.film.sharePictures'>
    drop: Call<'app.film.dropPictures'>
  }
  exports?(film: Film): {
    start: Call<'app.film.export'>
    cancel: Call<'app.film.cancelExport'>
  }
  runTool?(film: Film, tool: Tool, signal: AbortSignal): Promise<unknown>
}

// Only discovery reads manifests in main. The build entry and project modules stay in the utility process.
const discovery = import.meta.glob<Pick<Parts, 'findProjects'>>('../../film/worker/projects.ts', { eager: true })
export const parts: Parts = {
  findProjects: (folder) => discovery['../../film/worker/projects.ts']?.findProjects(folder) ?? Promise.resolve([]),
  ...work,
}
