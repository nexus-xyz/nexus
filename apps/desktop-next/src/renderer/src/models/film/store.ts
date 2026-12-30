import { useEffect } from 'react'
import type { FilmComposition, FilmState } from '@shared/contract'
import { call, on } from '@/services/platform'
import { onScopeReset, scopedStore } from '../scope'

export type OpenFilm = FilmState & { open: FilmComposition; revision: string }
export function isOpen(state: FilmState): state is OpenFilm {
  return !state.none && !!state.open && !!state.revision
}

type Mirror = Record<string, FilmState | null | undefined>
export const useFilms = scopedStore<Mirror>(() => ({}))
const watches = new Map<string, { count: number; stop(): void }>()
onScopeReset(() => {
  for (const watch of watches.values()) watch.stop()
  watches.clear()
})

/** Listen first. A push can overtake the initial answer, or a whole watch can end before it arrives. */
export function watchFilm(session: string) {
  const existing = watches.get(session)
  if (existing) existing.count++
  else {
    let active = true
    let heard = false
    const off = on('app.film.changed', (state) => {
      if (active && state.session === session) {
        heard = true
        useFilms.setState({ [session]: state })
      }
    })
    watches.set(session, {
      count: 1,
      stop() {
        active = false
        off()
        void call('app.film.watch', { session, on: false }).catch(() => {})
        useFilms.setState({ [session]: undefined })
      },
    })
    void call('app.film.watch', { session, on: true }).catch(() => null).then((state) => {
      if (active && !heard) useFilms.setState({ [session]: state?.session === session ? state : null })
    })
  }
  const watch = watches.get(session)!
  return () => {
    if (watch !== watches.get(session) || --watch.count) return
    watches.delete(session)
    watch.stop()
  }
}

export function useFilm(session: string) {
  useEffect(() => watchFilm(session), [session])
  return useFilms((all) => all[session])
}
