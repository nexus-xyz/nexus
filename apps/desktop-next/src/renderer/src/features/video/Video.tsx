import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState, useSyncExternalStore, type KeyboardEvent } from 'react'
import type { FilmPicked } from '@shared/film/messages'
import { markers } from '@/models/film/geometry'
import { useFilmNotes, type NoteTarget } from '@/models/film/notes'
import { startNote } from '@/models/film/notesWrite'
import { Playback } from '@/models/film/playback'
import { connectFilm } from '@/models/film/port'
import { isOpen, useFilm, type OpenFilm } from '@/models/film/store'
import { keysOf, normalKeys } from '@/models/keys'
import { commands } from '@/models/registry'
import { useLive } from '@/models/sessions/live'
import { setCommenting } from '@/models/workbench/follow'
import { call } from '@/services/platform'
import { Button, EmptyState, Spinner } from '@/ui'
import { Empty, Reload } from './Empty'
import { editorKey, focusStage, pageKeys, press } from './keys'
import { NoteAt } from './noteBox'
import { Stage } from './Stage'
import { Timeline } from './Timeline'
import { Status, Toolbar } from './Toolbar'
import { Transport } from './Transport'

// The first live snapshot is history. Only a new end while Video is open can leave a version.
function useTurnVersions(session: string) {
  const end = useLive(session, (live) => !live.loaded || live.kept ? undefined : live.ended ?? null)
  const last = useRef<{ session: string; end: string | null }>(undefined)
  useEffect(() => {
    if (end === undefined) return
    if (end && last.current?.session === session && last.current.end !== end) {
      void call('app.film.keepVersion', { session }).catch(() => {})
    }
    last.current = { session, end }
  }, [session, end])
}

export function Video({ session }: { session: string }) {
  const state = useFilm(session)
  useTurnVersions(session)
  return (
    <div data-testid="video" data-session={session} className="@container flex h-full min-h-0 flex-col overflow-hidden text-foreground">
      {state === undefined ? <div role="status" aria-label="Loading video" className="m-auto"><Spinner /></div> :
        state === null ? <EmptyState className="m-auto" title="Couldn't open Video" action={<Reload session={session} />} /> : (
          <>
            <Toolbar key={state.project} state={state} />
            {!state.asking && <Status state={state} />}
            {isOpen(state) && !state.asking ? <Editor key={JSON.stringify([state.project, state.open.id])} film={state} /> :
              <div className="scroll-y flex flex-1 flex-col justify-center break-words"><Empty state={state} /></div>}
          </>
        )}
    </div>
  )
}

function Editor({ film }: { film: OpenFilm }) {
  const { session, revision, open: { id, duration, fps, width, height } } = film
  const root = useRef<HTMLDivElement>(null)
  const timeline = useRef<{ zoom(factor: number): void }>(null)
  const [playback] = useState(() => new Playback(revision, film.open))
  const lost = useSyncExternalStore(playback.subscribe, () => playback.get().lost)
  const [retry, reconnect] = useState(0)
  const [target, write] = useState<NoteTarget>()
  const notes = markers(useFilmNotes(session), id, duration, film.project)

  const note = (pick?: FilmPicked) => {
    if (target) return
    playback.pauseAt((frame) => {
      const range = pick ? null : playback.get().range
      const from = range?.from ?? pick?.frame ?? frame
      const next = {
        project: film.project ?? undefined, revision, composition: id, from, to: range?.to ?? null, fps,
        area: pick?.area ?? null, element: pick?.element ?? null,
        scene: film.timeline?.scenes.find((scene) => scene.from <= from && from < scene.to)?.name ?? null,
        version: film.versions.find((version) => version.id === film.showing)?.number ?? null,
      }
      startNote(session, next)
      write(next)
    })
  }
  useEffect(() => {
    if (!target) return
    setCommenting(session, true)
    return () => { setCommenting(session, false) }
  }, [target, session])

  const key = (keyName: string, repeat = false) => {
    const name = keyName === 'c' ? 'C' : keyName === 'Space' ? ' ' : keyName
    if (target) return false
    const reserved = commands.every().some((command) => command.keys && normalKeys(command.keys) === name)
    if (repeat && (name === ' ' || name === 'C')) return !reserved
    return press(name, playback, duration, note, (factor) => timeline.current?.zoom(factor), reserved)
  }
  const tabbed = useRef(false)
  const down = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.defaultPrevented || event.nativeEvent.isComposing || !(event.target instanceof Element)) return
    const name = editorKey(keysOf(event.nativeEvent), event.target, tabbed.current)
    if (name && key(name, event.repeat)) {
      event.preventDefault()
      event.stopPropagation()
      if (name === 'Escape') focusStage(session)
    }
  }
  const picked = useEffectEvent((pick: FilmPicked) => note(pick))
  const fromPage = useEffectEvent((name: string) => {
    if (pageKeys(document)) key(name)
  })
  const close = () => {
    write(undefined)
    focusStage(session)
  }

  useLayoutEffect(() => {
    const request = new AbortController()
    const stop = playback.connect(revision, { id, duration, fps, width, height },
      () => connectFilm(session, request.signal), { key: fromPage, picked })
    return () => {
      request.abort()
      stop()
    }
  }, [playback, revision, id, duration, fps, width, height, session, retry])

  return (
    <div ref={root} onKeyDown={down} onPointerDownCapture={() => { tabbed.current = false }}
      onFocusCapture={(event) => { tabbed.current = event.target.matches(':focus-visible') }}
      className="relative flex min-h-0 flex-1 flex-col">
      {lost && <div role="alert" className="flex items-center justify-between gap-2 px-3 py-1.5 text-sm">
        Couldn't reach the film. Try again.
        <Button size="sm" variant="ghost" onClick={() => reconnect(retry + 1)}>Try again</Button>
      </div>}
      <Stage film={film} area={target?.area} onReturn={() => playback.get().lost && reconnect((n) => n + 1)} />
      <Transport playback={playback} film={film.open} note={() => note()} />
      <Timeline ref={timeline} film={film} playback={playback} notes={notes} />
      {target && <NoteAt session={session} target={target} root={root} onClose={close} />}
    </div>
  )
}
