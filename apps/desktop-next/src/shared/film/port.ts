/** How the preload script hands a window the port to a film's clock. The context bridge cannot carry one. */
export interface FilmPort {
  kind: 'nexus:film-port'
  session: string
}
export const isFilmPort = (data: unknown): data is FilmPort => typeof data === 'object' && data !== null && (data as FilmPort).kind === 'nexus:film-port' && typeof (data as FilmPort).session === 'string'
