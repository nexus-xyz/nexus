import { useLayoutEffect, useRef, useSyncExternalStore } from 'react'
import { ChevronFirst, ChevronLast, MessageSquarePlus, SquareDashedMousePointer, Pause, Play, Repeat, SquareDashed, StepBack, StepForward, Volume2, VolumeX } from 'lucide-react'
import type { FilmComposition } from '@shared/contract'
import { time } from '@/models/film/geometry'
import type { Playback } from '@/models/film/playback'
import { Button, IconButton, Menu, MenuCheckItem, MenuContent, MenuTrigger, Popover, PopoverContent, PopoverTrigger, Spinner } from '@/ui'

interface Props {
  film: FilmComposition
  playback: Playback
}

export function Readout({ film, playback }: Props) {
  const stamp = useRef<HTMLSpanElement>(null)
  const { duration, fps } = film
  useLayoutEffect(() => {
    const node = stamp.current!
    const text = document.createTextNode('')
    node.replaceChildren(text)
    const total = time(duration, fps)
    const short = time(duration, fps, false)
    let width = 0
    let previous = -1
    const draw = (frame: number) => {
      if (frame === previous) return
      previous = frame
      const value = `${time(frame, fps)} / ${width >= 440 ? total : short}` + (width >= 720 ? ` · frame ${frame}` : '')
      if (text.data !== value) text.data = value
    }
    const sizes = new ResizeObserver(([entry]) => {
      width = entry!.borderBoxSize[0]!.inlineSize
      previous = -1
      draw(playback.frame())
    })
    sizes.observe(node.parentElement!)
    const stop = playback.draw(draw)
    return () => {
      sizes.disconnect()
      stop()
    }
  }, [playback, fps, duration])

  return (
    <span ref={stamp} role="timer" aria-label="Current time" className="mr-auto pl-1 font-mono text-xs whitespace-nowrap tabular-nums @min-[640px]:flex-1"
      onPointerEnter={(event) => { event.currentTarget.title = `frame ${playback.frame()} · ${fps} fps` }} />
  )
}

export function Transport({ film, playback, note }: Props & { note(): void }) {
  const { duration } = film
  const { ready, playing, waiting, point, repeat, rate, muted, volume, range } = useSyncExternalStore(playback.subscribe, playback.get, playback.get)
  return (
    <div className="flex shrink-0 items-center gap-0 border-y border-border px-1 py-1.5 @min-[440px]:gap-0.5 @min-[440px]:px-2 @max-[440px]:[&_button[aria-label]:not([aria-haspopup=menu])]:size-6">
      <Readout film={film} playback={playback} />
      <span className="size-3.5 shrink-0">{waiting && <span role="status" aria-label="Buffering"><Spinner size={14} /></span>}</span>
      <div data-transport className="flex items-center">
        <IconButton side="bottom" icon={ChevronFirst} className="@max-[520px]:hidden" label="Go to start" shortcut={['Home']} disabled={!ready} onClick={() => playback.step(-duration)} />
        <IconButton side="bottom" icon={StepBack} label="Previous frame" shortcut={['←']} disabled={!ready} onClick={() => playback.step(-1)} />
        <IconButton side="bottom" icon={playing ? Pause : Play} label={playing ? 'Pause' : 'Play'} shortcut={['Space']} disabled={!ready} className="text-foreground" onClick={() => playback.play(!playing)} />
        <IconButton side="bottom" icon={StepForward} label="Next frame" shortcut={['→']} disabled={!ready} onClick={() => playback.step(1)} />
        <IconButton side="bottom" icon={ChevronLast} className="@max-[520px]:hidden" label="Go to end" shortcut={['End']} disabled={!ready} onClick={() => playback.step(duration)} />
        <IconButton side="bottom" icon={Repeat} label={range ? 'Loop selection' : 'Loop video'} disabled={!ready} active={repeat} aria-pressed={repeat} onClick={() => playback.repeat(!repeat)} />
      </div>
      <Menu>
        <MenuTrigger asChild><Button size="sm" variant="ghost" disabled={!ready} aria-label="Playback speed" className="px-1! text-xs! tabular-nums">{rate}×</Button></MenuTrigger>
        <MenuContent side="bottom" align="end">
          {[0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 4].map((speed) =>
            <MenuCheckItem key={speed} checked={rate === speed} onSelect={() => playback.rate(speed)}>{speed}×</MenuCheckItem>)}
        </MenuContent>
      </Menu>
      <Popover>
        <PopoverTrigger asChild><IconButton side="bottom" icon={muted || volume === 0 ? VolumeX : Volume2} disabled={!ready} label="Volume" /></PopoverTrigger>
        <PopoverContent side="bottom" align="end" className="flex w-52 items-center gap-2 p-2">
          <IconButton side="bottom" icon={muted ? VolumeX : Volume2} label={muted ? 'Unmute' : 'Mute'} onClick={() => playback.volume(volume || 1, !muted)} />
          <input type="range" min={0} max={100} value={muted ? 0 : Math.round(volume * 100)} aria-label="Volume level" className="min-w-0 flex-1 accent-primary" onChange={(e) => playback.volume(e.currentTarget.valueAsNumber / 100, false)} />
        </PopoverContent>
      </Popover>
      <div className="flex flex-1 justify-end">
        <IconButton side="bottom" icon={SquareDashedMousePointer} label="Select an element" disabled={!ready} active={point === 'element'} aria-pressed={point === 'element'} onClick={() => playback.point(point === 'element' ? null : 'element')} />
        <IconButton side="bottom" icon={SquareDashed} label="Select an area" disabled={!ready} active={point === 'area'} aria-pressed={point === 'area'} onClick={() => playback.point(point === 'area' ? null : 'area')} />
        <IconButton side="bottom" icon={MessageSquarePlus} label="Add note" shortcut={['C']} disabled={!ready} onClick={note} />
      </div>
    </div>
  )
}
