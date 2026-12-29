import { useEffect, useMemo, useRef } from 'react'
import type { FilmSound } from '@shared/contract'
import type { Range } from '@/models/film/clock'
import { stack, strip, visible, type View } from '@/models/film/geometry'
import { Pictures } from '@/models/film/pictures'
import type { OpenFilm } from '@/models/film/store'
import { call } from '@/services/platform'
import { Button, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'

interface Row {
  film: OpenFilm
  view: View
  select(range: Range): void
}

export function Filmstrip({ film, view, select }: Row) {
  const { session, revision } = film
  const pictures = useMemo(() => new Pictures((frames) => call('app.film.pictures', { session, revision, frames, width: 160 })), [session, revision])
  const images = useRef(new Map<number, HTMLImageElement>())
  const { cells, scenes } = useMemo(() => strip(view, film.open, film.timeline?.scenes ?? []), [view, film.open, film.timeline?.scenes])
  // A late picture changes one image, even while the film is playing.
  useEffect(() => pictures.show(cells.map((cell) => cell.frame), (frame, url) => {
    images.current.get(frame)?.setAttribute('src', url)
  }), [pictures, cells])
  return (
    <div className="relative h-16 overflow-hidden rounded-sm bg-muted" role="group" aria-label="Scenes">
      {cells.map(({ frame, left, width }) => {
        const url = pictures.get(frame)
        return <div key={frame} className="absolute inset-y-0 overflow-hidden" style={{ left, width }}>
          <img ref={(node) => {
            if (node) images.current.set(frame, node)
            else images.current.delete(frame)
          }} draggable={false} alt="" src={url} className="h-full max-w-none" style={{ width: Math.max(width, 64 * film.open.width / film.open.height) }} />
        </div>
      })}
      {scenes.map(({ clip, left, width, offset }) => (
        <div key={clip.id} style={{ left, width }} title={clip.name}
          className={`absolute inset-y-0 flex items-end overflow-hidden ${width >= 8 && offset === 0 ? 'border-l-2 border-background' : ''}`}>
          {width > 36 && <span data-scene onDoubleClick={() => select(clip)} className="mx-1 mb-1 truncate rounded-xs bg-background px-1.5 py-0.5 text-xs font-medium">{clip.name}</span>}
        </div>
      ))}
    </div>
  )
}

const names = { music: 'Music', voice: 'Voice', effects: 'Effects' }

export function SoundRow({ film, view, track, select }: Row & { track: FilmSound['track'] }) {
  const { lanes, extra } = useMemo(() => stack(film.timeline?.sounds.filter((clip) => clip.track === track) ?? []), [film.timeline, track])
  const more = visible(view, extra)
  const height = lanes.length > 1 ? 16 : 24
  const right = Math.max(...more.map(({ left, width }) => left + width))
  return (
    <div role="group" aria-label={names[track]} className="relative mt-1 overflow-hidden rounded-xs bg-well" style={{ height: height * lanes.length }}>
      {lanes.map((clips, lane) => visible(view, clips).map(({ left, width, clip }) => (
        <button key={clip.id} type="button" style={{ left, width: Math.max(4, width), height, top: lane * height }}
          title={clip.name} aria-label={clip.name} onClick={() => select(clip)}
          className="transition-state press absolute truncate rounded-xs border border-background bg-selected text-left text-xs hover:bg-control-hover focus-visible:outline-offset-[-2px]">
          {width > 32 && <span className="px-1.5">{clip.name}</span>}
        </button>
      )))}
      {!!more.length && (
        <div className="absolute top-0" style={{ left: Math.max(view.left, Math.min(right + 4, view.left + view.width - 42)) }}>
          <Menu>
            <MenuTrigger asChild>
              <Button size="sm" className="h-5 px-1! text-xs!" aria-label={`${more.length} more sounds`}>+{more.length}</Button>
            </MenuTrigger>
            <MenuContent align="end" className="max-w-64">
              {more.map(({ clip }) => <MenuItem key={clip.id} onSelect={() => select(clip)}>{clip.name}</MenuItem>)}
            </MenuContent>
          </Menu>
        </div>
      )}
    </div>
  )
}
