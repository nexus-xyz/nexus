import { keyCaps } from '@/models/keys'
import { Square } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { cn } from '@/lib/cn'
import { clock } from '@/lib/format'
import { platform } from '@/services/platform'
import { Button, Pill, Tooltip } from '@/ui'
import { openSettings, stop, wave } from './run'
import { type Note, useDictation } from './state'
import { BARS, look } from './wave'

const LINKS: Record<NonNullable<Note['link']>, string> = { choose: 'Choose a microphone', allow: 'Open System Settings' }

/** Where the microphone was: the voice, how long it listens, and Stop. Gray and flat until the person can speak. */
export function Listening({ onStop }: { onStop(): void }) {
  const starting = useDictation((s) => s.phase === 'starting')
  const microphone = useDictation((s) => s.microphone)
  useEffect(() => {
    // Before the message box hears of it, where it stops the agent.
    const press = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.isComposing) return
      event.preventDefault()
      event.stopImmediatePropagation()
      stop()
    }
    window.addEventListener('keydown', press, true)
    return () => window.removeEventListener('keydown', press, true)
  }, [])
  const meter = (
    <span className="flex items-center gap-2">
      <Voice starting={starting} />
      <Timer />
    </span>
  )
  return (
    <span role="group" data-listening={starting ? 'starting' : 'ready'} aria-label={starting ? 'Starting to listen' : 'Listening'} className="flex h-7 w-47 shrink-0 items-center justify-end gap-2">
      <span role="status" className="sr-only">
        {starting ? 'Starting…' : 'Speak now'}
      </span>
      {microphone ? <Tooltip label={`Listening on ${microphone}`}>{meter}</Tooltip> : meter}
      <Tooltip label="Stop dictating" shortcut={keyCaps('Escape')}>
        <button type="button" data-morph aria-label="Stop dictating" onClick={onStop} className="transition-state press flex size-7 shrink-0 items-center justify-center rounded-tool bg-strong hover:opacity-85">
          <Square aria-hidden className="size-2.5 fill-current text-background" strokeWidth={3} />
        </button>
      </Tooltip>
    </span>
  )
}

const WIDTH = 112
const HEIGHT = 28
const THICK = 2.4
const less = matchMedia('(prefers-reduced-motion: reduce)')

/** The voice as bars. On a canvas: it moves with each frame, and React draws nothing for it. */
function Voice({ starting }: { starting: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const since = useRef<number>(undefined)
  useEffect(() => void (since.current = starting ? undefined : performance.now()), [starting])
  useEffect(() => {
    const at = canvas.current!
    const pen = at.getContext('2d')
    if (!pen) return
    let frame = 0
    let count = 0
    let color = ''
    const draw = () => {
      frame = requestAnimationFrame(draw)
      const now = performance.now()
      const scale = devicePixelRatio || 1
      if (at.width !== Math.round(WIDTH * scale)) {
        at.width = Math.round(WIDTH * scale)
        at.height = Math.round(HEIGHT * scale)
      }
      // The theme can change meanwhile. Asked at each frame, it would cost more than the drawing.
      if (count++ % 30 === 0) color = getComputedStyle(at).color
      pen.setTransform(scale, 0, 0, scale, 0, 0)
      pen.clearRect(0, 0, WIDTH, HEIGHT)
      pen.fillStyle = color
      const still = less.matches || document.documentElement.hasAttribute('data-reduce-motion')
      const ready = since.current === undefined ? undefined : now - since.current
      for (let bar = 0; bar < BARS; bar++) {
        const { height, solid } = look(bar, wave.at(bar, now), now, ready, still)
        pen.globalAlpha = solid
        pen.beginPath()
        pen.roundRect(((bar + 0.5) * WIDTH) / BARS - THICK / 2, (HEIGHT - height) / 2, THICK, height, THICK / 2)
        pen.fill()
      }
    }
    draw()
    return () => cancelAnimationFrame(frame)
  }, [])
  return <canvas ref={canvas} aria-hidden className="shrink-0 text-foreground" style={{ width: WIDTH, height: HEIGHT }} />
}

/** How long it listens. Nothing while it starts: a clock that runs would say "speak". */
function Timer() {
  const since = useDictation((s) => s.since)
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 500)
    return () => clearInterval(timer)
  }, [])
  return <span className="w-8 shrink-0 text-right font-mono text-xs text-muted-foreground tabular-nums">{since ? clock(Math.max(0, now - since)) : ''}</span>
}

/** What the person must know of it: a pill over the box it writes in. On New session it is under it, where nothing moves the box. */
export function Noted({ within }: { within(): Element | null }) {
  const note = useDictation((s) => s.note)
  const field = useDictation((s) => s.field)
  const [place, setPlace] = useState<Element | null>(null)
  // eslint-disable-next-line react-hooks/exhaustive-deps, react-hooks/set-state-in-effect -- the box is there once
  useEffect(() => setPlace(within()), [])
  if (!note || !place) return null
  // A web page cannot open the settings of the computer, and the browser asks for the microphone in its own way.
  const inBrowser = note.link === 'allow' && !platform().has.desktop
  const link = inBrowser ? undefined : note.link
  const follow = () => {
    if (note.link === 'allow') return void openSettings('privacy')
    // The device menu replaces the listening controls when dictation stops.
    stop()
    useDictation.setState({ menu: field })
  }
  return createPortal(
    <Pill role="status" data-dictation-note className={cn('self-center', field === 'home' ? 'mt-2' : 'order-first mb-2')}>
      <span className="min-w-0">{note.words}{inBrowser && ". Allow it in your browser's site settings."}</span>
      {link && (
        <Button size="sm" variant="ghost" onClick={follow}>
          {LINKS[link]}
        </Button>
      )}
    </Pill>,
    place,
  )
}
