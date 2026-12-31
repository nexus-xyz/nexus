import { cn } from '@/lib/cn'
import { useCalm } from '@/lib/useCalm'
import { Swap } from '@/ui'
import { CallLogo } from './CallLogo'

export { callNow, liveCall } from '../callWords'

/** How long one call stays at least, in ms. Agents make ten a second, and nobody reads so fast. */
const LEAST = 400

/** The call that runs (`liveCall`). The next one takes its place: logo and words fade and slide as one. `at-once`: it is news for the person. */
export function LiveCall({ call, atOnce, still, className }: { call: string; atOnce?: boolean; still?: boolean; className?: string }) {
  const calm = useCalm(call, LEAST)
  const shown = atOnce ? call : calm
  const [service, words, about] = shown.split('\n')
  return (
    <Swap of={shown} line className={className}>
      {service && <CallLogo key={service} service={service} />}
      <span className={cn('max-w-full shrink-0 truncate', !still && 'shimmer')}>{words}</span>
      {about && <span title={about} className="min-w-0 truncate font-mono text-xs text-muted-foreground">{about}</span>}
    </Swap>
  )
}
