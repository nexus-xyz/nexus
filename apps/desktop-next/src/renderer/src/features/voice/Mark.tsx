import { useEffect, useRef } from 'react'
import { LogoMark } from '@/ui'
import type { VoiceState } from './call'
import { voiceLevel } from './level'
import { fade, FRAME, LAYERS, MarkMotion, ringPath } from './motion'

/** 120 px, with room for the ring around it. */
const SIZE = 120
const ROOM = SIZE * 1.7
/** The mark's thickest line on the screen, so that a large mark does not get heavy. */
const MOST_STROKE = 1.6
/** What one of its units is on the screen (ui/Logo). */
const UNIT = (SIZE / 168) * 0.8853

const less = matchMedia('(prefers-reduced-motion: reduce)')
const stands = () => less.matches || document.documentElement.hasAttribute('data-reduce-motion')

/** The mark is the voice: its light carries the state, with a quiet ring of the level around it. */
export function Mark({ state }: { state: VoiceState }) {
  const box = useRef<HTMLDivElement>(null)
  const ring = useRef<SVGPathElement>(null)
  const motion = useRef<MarkMotion>(undefined)
  const wake = useRef<() => void>(undefined)
  const stateNow = useRef(state)

  useEffect(() => {
    const mark = (motion.current = new MarkMotion())
    const svg = box.current!.querySelector<SVGElement>('[data-mark]')!
    const layers = [...svg.querySelectorAll<SVGPathElement>('path')].slice(0, LAYERS)
    for (const layer of layers) {
      const width = Number(layer.getAttribute('stroke-width')) || 1
      layer.style.strokeWidth = String(Math.min(width, MOST_STROKE / UNIT))
    }
    let last: number | undefined
    let frame: number | undefined
    let seen = state
    const draw = (now: number) => {
      frame = requestAnimationFrame(draw)
      const dt = last === undefined ? FRAME : now - last
      if (dt < FRAME - 2) return
      last = now
      const next = mark.tick(Math.min(dt, 250), voiceLevel.now, stands())
      if (seen === 'speaking') voiceLevel.now = fade(voiceLevel.now, dt)
      layers.forEach((layer, at) => {
        layer.style.opacity = next.layers[at]!.opacity.toFixed(3)
        layer.style.scale = next.layers[at]!.scale.toFixed(4)
      })
      svg.style.opacity = next.mark.toFixed(3)
      svg.style.rotate = `${next.angle.toFixed(2)}deg`
      ring.current!.style.opacity = next.ring.toFixed(3)
      if (next.ring > 0.001) ring.current!.setAttribute('d', ringPath(next.ticks))
      if (next.moves) return
      cancelAnimationFrame(frame)
      frame = last = undefined
    }
    wake.current = () => {
      seen = stateNow.current
      mark.set(seen)
      frame ??= requestAnimationFrame(draw)
    }
    wake.current()
    return () => void (frame !== undefined && cancelAnimationFrame(frame))
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once: the state comes by `wake`
  }, [])

  useEffect(() => {
    stateNow.current = state
    wake.current?.()
  }, [state])

  return (
    <div ref={box} data-voice-mark={state} aria-hidden className="relative flex shrink-0 items-center justify-center" style={{ width: ROOM, height: ROOM }}>
      <svg viewBox="-85 -85 170 170" className="absolute inset-0 text-faint">
        <path ref={ring} fill="none" stroke="currentColor" strokeWidth="1.2" className="opacity-0" />
      </svg>
      <span data-mark className="text-strong" style={{ width: SIZE, height: SIZE }}>
        <LogoMark className="size-full" />
      </span>
      {/* Needs you: a dot under the mark. */}
      {state === 'needs-you' && <span className="animate-fade absolute size-1.5 rounded-full bg-strong" style={{ top: ROOM / 2 + 66 }} />}
    </div>
  )
}
