import { cn } from '@/lib/cn'
import { pulseOf } from '../crewTree'
import { type Hue, INK } from '../hues'

const WIDTH = 60
const HEIGHT = 14
const MINUTES = 30

/**
 * How busy an agent was over the last half hour, a bar a minute, the newest at the right. Steady bars are work, a flat
 * line is silence, and the same spike again and again is a loop. The newest bar fades in with each step; nothing moves.
 */
export function Pulse({ beats, at, hue }: { beats: readonly number[]; at: number; hue: Hue }) {
  const bars = pulseOf(beats, at, MINUTES)
  const step = WIDTH / MINUTES
  const width = step * 0.6
  return (
    <svg aria-hidden width={WIDTH} height={HEIGHT} viewBox={`0 0 ${WIDTH} ${HEIGHT}`} className={cn('shrink-0', INK[hue])}>
      {bars.map((size, i) =>
        size === 0 ? (
          <rect key={i} x={i * step} y={HEIGHT / 2 - 0.5} width={width} height={1} className="fill-border" />
        ) : (
          <rect
            // Drawn again, and so faded in, with each step that comes.
            key={i === MINUTES - 1 ? `now-${beats.length}` : i}
            x={i * step}
            y={(HEIGHT - Math.max(2, size * HEIGHT)) / 2}
            width={width}
            height={Math.max(2, size * HEIGHT)}
            rx={0.75}
            fill="currentColor"
            className={i === MINUTES - 1 ? 'animate-fade' : undefined}
          />
        ),
      )}
    </svg>
  )
}
