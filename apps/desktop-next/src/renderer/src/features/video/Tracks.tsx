import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { FilmSound } from '@shared/contract'
import type { Range } from '@/models/film/clock'
import { inView, rows, stack, tiles, visible, type View } from '@/models/film/geometry'
import { Pictures } from '@/models/film/pictures'
import type { OpenFilm } from '@/models/film/store'
import { cn } from '@/lib/cn'
import { call } from '@/services/platform'
import { Button, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'

interface Row {
  film: OpenFilm
  view: View
  select(range: Range): void
}

/** A row when there is more than one, in px: half of the single row, so that two take the room of one. */
const ROW = 32
/** The most that the rows take, as `max-h-20`. */
const TALL = 80

export function Filmstrip({ film, view, select }: Row) {
  const { session, revision } = film
  const pictures = useMemo(() => new Pictures((frames) => call('app.film.pictures', { session, revision, frames, width: 160 })), [session, revision])
  const box = useRef<HTMLDivElement>(null)
  const { count, placed } = useMemo(() => rows(film.timeline?.scenes ?? []), [film.timeline?.scenes])
  const rowOf = useMemo(() => new Map(placed.map(({ clip, row }) => [clip, row])), [placed])
  const cells = useMemo(() => tiles(view, film.open), [view, film.open])
  const many = count > 1
  // A film can have thousands of rows: only those in view are drawn. Infinity is the bottom.
  const [top, setTop] = useState(Infinity)
  const { low, high } = inView(count, top, Math.min(TALL, count * ROW), ROW)
  const scenes = visible(view, placed.filter(({ row }) => row >= low && row <= high).map(({ clip }) => clip))
  const ratio = film.open.width / film.open.height
  // A late picture changes its images only, even while the film is playing.
  useEffect(() => pictures.show(cells.map((cell) => cell.frame), (frame, url) => {
    for (const image of box.current!.querySelectorAll(`img[data-frame="${frame}"]`)) image.setAttribute('src', url)
  }), [pictures, cells])
  // The bottom row, where the single row was, is in view first. The scroll event then says where that is.
  useLayoutEffect(() => void (box.current!.scrollTop = box.current!.scrollHeight), [count])
  const picture = (frame: number, width: number) => (
    <img data-frame={frame} draggable={false} alt="" src={pictures.get(frame)} className={cn('h-full max-w-none', many && 'object-cover')} style={{ width: many ? width : Math.max(width, 64 * ratio) }} />
  )
  const label = (clip: (typeof scenes)[number]['clip'], width: number) =>
    width > 36 && <span data-scene onDoubleClick={() => select(clip)} className="mx-1 mb-1 truncate rounded-xs bg-background px-1.5 py-0.5 text-xs font-medium">{clip.name}</span>
  return (
    <div ref={box} data-rows={many || undefined} onScroll={(e) => setTop(e.currentTarget.scrollTop)} className={cn('relative rounded-sm', many ? 'scroll-y max-h-20 overscroll-y-contain [scrollbar-width:none]' : 'h-16 overflow-hidden bg-muted')} role="group" aria-label="Scenes">
      {many ? (
        <div className="relative" style={{ height: count * ROW }}>
          {scenes.map(({ clip, left, width, offset }) => (
            <div key={clip.id} title={clip.name} className="absolute" style={{ left, width: Math.max(2, width), height: ROW, top: (count - 1 - rowOf.get(clip)!) * ROW }}>
              <div className="absolute inset-x-0 top-0 bottom-0.5 overflow-hidden rounded-xs bg-muted">
                {cells.filter((cell) => cell.left < left + width && cell.left + cell.width > left).map((cell) => (
                  <div key={cell.frame} className="absolute inset-y-0" style={{ left: cell.left - left, width: cell.width }}>{picture(cell.frame, cell.width)}</div>
                ))}
                <div className={cn('absolute inset-0 flex items-end overflow-hidden', width >= 8 && offset === 0 && 'border-l-2 border-background')}>{label(clip, width)}</div>
              </div>
            </div>
          ))}
        </div>
      ) : <>
        {cells.map(({ frame, left, width }) => <div key={frame} className="absolute inset-y-0 overflow-hidden" style={{ left, width }}>{picture(frame, width)}</div>)}
        {scenes.map(({ clip, left, width, offset }) => (
          <div key={clip.id} style={{ left, width }} title={clip.name}
            className={`absolute inset-y-0 flex items-end overflow-hidden ${width >= 8 && offset === 0 ? 'border-l-2 border-background' : ''}`}>
            {label(clip, width)}
          </div>
        ))}
      </>}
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
