import type { FilmPlace } from '@shared/ipc'
import { type Engine, folderOf } from './place'

/** The folder of a session on this computer, and whether the person trusts it now. Unknown counts as no. */
export async function filmPlace(engine: Engine, session: string): Promise<FilmPlace> {
  const [folder, trusted] = await Promise.all([folderOf(engine, session), engine.trusted(session).catch(() => null)])
  return { folder, trusted: trusted === true }
}
