import { ArrowUp, Check, MessageSquare, Minus, Plus, UnfoldHorizontal, X } from 'lucide-react'
import { useImperativeHandle, useLayoutEffect, useRef, useState, useSyncExternalStore, type Ref } from 'react'
import { cn } from '@/lib/cn'
import { messageBox } from '@/models/box'
import { fit, ticks, time, zoom, type View } from '@/models/film/geometry'
import type { FilmNote } from '@/models/film/notes'
import type { Playback } from '@/models/film/playback'
import type { OpenFilm } from '@/models/film/store'
import { IconButton, Button, Icon } from '@/ui'
import { Thumb, useScrub } from './Scrub'
import { Filmstrip, SoundRow } from './Tracks'
import { focusStage } from './keys'

interface Props {
  film: OpenFilm
  playback: Playback
  notes: FilmNote[]
  ref: Ref<{ zoom(factor: number): void }>
}

export function Timeline({ film, playback, notes, ref }: Props) {
  const { duration, fps } = film.open
  const ready = useSyncExternalStore(playback.subscribe, () => playback.get().ready, () => false)
  const range = useSyncExternalStore(playback.subscribe, () => playback.get().range, () => playback.get().range)
  const point = useSyncExternalStore(playback.subscribe, () => playback.get().point, () => playback.get().point)
  const waiting = notes.filter((note) => note.state === 'waiting').length
  const scroll = useRef<HTMLDivElement>(null)
  const head = useRef<HTMLDivElement>(null)
  const ruler = useRef<HTMLDivElement>(null)
  const [measured, setView] = useState<View>(() => fit(1, duration))
  const view = measured.duration === duration ? measured : fit(measured.width, duration)
  const scrub = useScrub(view, playback, ruler)
  const tracks = (['music', 'voice', 'effects'] as const).filter((track) => film.timeline?.sounds.some((sound) => sound.track === track))
  const select = ({ from, to }: { from: number; to: number }) => {
    playback.play(false)
    playback.seek(from)
    playback.range({ from, to })
  }
  const scale = view.scale
  const change = (factor: number) => {
    const x = playback.frame() * scale - view.left
    setView(zoom(view, factor, x < 0 || x > view.width ? view.width / 2 : x))
  }
  useImperativeHandle(ref, () => ({ zoom: change }))

  useLayoutEffect(() => {
    const node = scroll.current!
    const size = () => {
      const width = node.clientWidth
      if (!width) return
      setView((old) => {
        if (old.duration !== duration || old.width === 1 || old.scale * duration <= old.width + 1) return fit(width, duration)
        return zoom({ ...old, width }, 1, 0)
      })
    }
    const sizes = new ResizeObserver(size)
    sizes.observe(node)
    size()
    const wheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) {
        if (e.deltaX || !e.deltaY) return
        // Rows of clips scroll up and down first, while they have somewhere to go.
        const rows = (e.target as Element).closest('[data-rows]')
        if (rows && (e.deltaY < 0 ? rows.scrollTop > 0 : rows.scrollTop + rows.clientHeight < rows.scrollHeight - 1)) return
        if (node.scrollWidth <= node.clientWidth) return
        e.preventDefault()
        node.scrollLeft += e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? node.clientWidth : 1)
        return
      }
      e.preventDefault()
      const x = e.clientX - node.getBoundingClientRect().left
      setView((old) => zoom(old, Math.exp(-e.deltaY / 180), x))
    }
    node.addEventListener('wheel', wheel, { passive: false })
    return () => {
      node.removeEventListener('wheel', wheel)
      sizes.disconnect()
    }
  }, [duration])

  useLayoutEffect(() => {
    const node = scroll.current!
    node.scrollLeft = view.left
    let previous = -1
    let position = -1
    return playback.draw((frame) => {
      if (previous !== frame) head.current!.style.transform = `translateX(${frame * scale}px)`
      previous = frame
      if (position !== playback.settled) {
        position = playback.settled
        ruler.current!.setAttribute('aria-valuenow', String(position))
        ruler.current!.setAttribute('aria-valuetext', `${time(position, fps)} of ${time(duration, fps)}`)
      }
    })
  }, [view, playback, scale, duration, fps])

  return (
    <div className="relative shrink-0 px-3 pb-3">
      <div className="flex h-9 items-center gap-1 text-xs text-muted-foreground">
        {point ? <>
          <span role="status" className="truncate">{point === 'area' ? 'Drag an area on the video' : 'Click an element in the video'}</span>
          <Button size="sm" variant="ghost" onClick={() => {
            playback.point(null)
            focusStage(film.session)
          }}>Cancel</Button>
        </> : range ? <>
          <span className="truncate tabular-nums">{time(range.from, fps)} to {time(range.to, fps)}</span>
          <IconButton size="sm" icon={X} label="Clear selection" onClick={() => {
            playback.range(null)
            focusStage(film.session)
          }} />
        </> : film.timeline?.source === 'seen' ? <span className="truncate">Scenes found so far. Play to see the rest.</span> :
          <span className="truncate">Shift-drag to select time</span>}
        {!!waiting && <Button size="sm" variant="ghost" className="px-1! text-xs!" onClick={() => messageBox()?.focus()}>
          {waiting === 1 ? '1 note waiting' : `${waiting} notes waiting`}
        </Button>}
        <div className="flex-1" />
        <IconButton size="sm" icon={Minus} label="Zoom out" shortcut={['−']} onClick={() => change(0.5)} disabled={scale * duration <= view.width + 1} />
        <IconButton size="sm" icon={UnfoldHorizontal} label="Fit timeline" onClick={() => setView(fit(view.width, duration))} />
        <IconButton size="sm" icon={Plus} label="Zoom in" shortcut={['+']} onClick={() => change(2)} disabled={scale >= 24} />
      </div>
      <div ref={scroll} role="group" aria-label="Timeline"
        onScroll={(e) => {
          const left = e.currentTarget.scrollLeft
          setView((old) => old.left === left ? old : { ...old, left })
        }}
        {...scrub}
        className="scroll-x touch-none overflow-y-hidden select-none">
        <div className="relative cursor-crosshair overflow-hidden" style={{ width: Math.max(view.width, scale * duration) }}>
          <div ref={ruler} role="slider" tabIndex={0} aria-label="Position" aria-valuemin={0} aria-valuemax={duration - 1}
            aria-valuenow={0} aria-valuetext={`${time(0, fps)} of ${time(duration, fps)}`} className="relative h-6 overflow-hidden focus-visible:outline-offset-[-2px]">
            {ticks(view, fps).map((tick) => (
              <span key={tick.frame} className="absolute bottom-1 border-l border-track pl-1.5 font-mono text-xs text-faint" style={{ left: tick.left }}>{tick.label}</span>
            ))}
          </div>
          <div className="h-3.5" />
          {view.width > 1 && <Filmstrip key={film.revision} view={view} film={film} select={select} />}
          {tracks.map((one) => <SoundRow key={one} film={film} view={view} track={one} select={select} />)}
          {range && <div className="pointer-events-none absolute inset-y-0 border-x border-info bg-info/10" style={{ left: range.from * scale, width: (range.to - range.from) * scale }} />}
          {notes.map((note) => {
            const x = note.from * scale
            if (x < view.left || x >= view.left + view.width) return null
            const older = note.revision !== film.revision
            const state = { waiting: 'Waiting', sent: 'Sent', done: 'Film changed after' }[note.state]
            const label = `${state} note at ${time(note.from, fps)}. ${note.text}${older ? ' · Earlier version' : ''}`
            return <button key={note.id} type="button" aria-label={label} title={label} disabled={!ready}
              className="transition-state press absolute top-[19px] z-10 grid size-6 place-items-center rounded-xs hover:bg-hover"
              style={{ left: Math.max(0, Math.min(x - 12, scale * duration - 24)) }} onClick={() => {
                playback.play(false)
                playback.seek(note.from)
                playback.range(note.to === null ? null : { from: note.from, to: note.to })
              }}>
              <span className={cn('rounded-xs bg-background', older && 'text-muted-foreground')}>
                <Icon size={12} icon={{ waiting: MessageSquare, sent: ArrowUp, done: Check }[note.state]}
                  className={cn(older ? 'opacity-70' : { waiting: 'text-waiting', sent: 'text-info', done: 'text-success' }[note.state])} />
              </span>
            </button>
          })}
          <div ref={head} data-playhead aria-hidden className="pointer-events-none absolute inset-y-0 left-0 w-0.5 bg-failed will-change-transform">
            <div className="absolute -left-1 top-0 size-2.5 rounded-b-full bg-failed" />
          </div>
        </div>
      </div>
      <Thumb view={view} scroll={scroll} />
    </div>
  )
}
