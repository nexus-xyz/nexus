import type { FilmState, Rect } from '@shared/contract'
import type { FilmBuilt } from '@shared/film/messages'

/** A part by hash name, or an asset by its path from the project. */
export type KeptFiles = (path: string) => string | null

/** One authorized project of a session. Pictures are JPEG bytes. A change of project ends this object. */
export interface Film {
  readonly session: string
  readonly scope: string | null
  readonly folder: string
  readonly cache: string
  readonly state: FilmState
  readonly built: FilmBuilt | null
  readonly signal: AbortSignal
  /** Checks the files on disk and waits for their build. False: nobody can say that the picture is current. */
  settled(signal?: AbortSignal): Promise<boolean>
  picture(revision: string, frame: number, width: number, area?: Rect | null): Promise<Buffer | null>
  sheet(revision: string, frames: number[], width: number): Promise<Buffer | null>
  assetsUsed(revision: string): string[]
  showParts(built: FilmBuilt | null, files?: KeptFiles): void
  change(patch: Partial<FilmState>): void
  choose(composition: string): void
}
