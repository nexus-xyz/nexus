import { cn } from '@/lib/cn'
import { Turning } from '@/ui'
import { type Look, lookOf, nudgeOf, strokes, VIEW } from './rules/facet'

const drawn = new Map<string, { d: string; width: number }[]>()
/** Each look at each size is worked out once. */
function pathsOf(look: Look, size: number) {
  const key = `${look}:${size}`
  let paths = drawn.get(key)
  if (!paths) {
    paths = strokes(look, size).map(({ points, width }) => ({ d: `M${points.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join('L')}Z`, width }))
    drawn.set(key, paths)
  }
  return paths
}

/** A bot's mark, in the colour of the text around it. One at work turns slowly, and with reduced motion it stands turned. */
export function Facet({ look, size, working, className }: { look: Look; size: number; working?: boolean; className?: string }) {
  const nudge = nudgeOf(look)
  // It turns about the mark's own middle.
  const about = working ? { transformOrigin: `50% ${(50 * (VIEW + nudge)) / VIEW}%` } : undefined
  const drawn = (
    <svg aria-hidden width={size} height={size} viewBox={`${-VIEW} ${-VIEW - nudge} ${2 * VIEW} ${2 * VIEW}`} fill="none" stroke="currentColor" strokeLinejoin="round" className={cn('shrink-0 overflow-visible', !working && className)}>
      <g transform={working ? 'rotate(12)' : undefined}>
        {pathsOf(look, size).map(({ d, width }, at) => (
          <path key={at} d={d} strokeWidth={width} />
        ))}
      </g>
    </svg>
  )
  return working ? <Turning turn="animate-facet" className={className} style={about}>{drawn}</Turning> : drawn
}

export const BotMark = ({ bot, ...rest }: { bot: { avatar: string; id: string }; size: number; working?: boolean; className?: string }) => <Facet look={lookOf(bot)} {...rest} />
