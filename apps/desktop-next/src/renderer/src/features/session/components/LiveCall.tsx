import type { Row } from '@/models/sessions'
import { cn } from '@/lib/cn'
import { askedOf, isOwnCall, serviceOf, toolDetail, toolTarget, toolWords } from '@/lib/toolWords'
import { useCalm } from '@/lib/useCalm'
import { Swap } from '@/ui'
import { CallLogo } from './CallLogo'

/** How long one call stays at least, in ms. Agents make ten a second, and nobody reads so fast. */
const LEAST = 400

/** What a call that runs says, as text that compares: its service, its words and what it is about, a line each. */
export const liveCall = (words: string, about = '', service = '') => [service, words, about].join('\n')
export const callNow = ({ name, input }: Extract<Row, { kind: 'tool' }>, whole = false) => liveCall(toolWords(name, input).now, (whole ? toolDetail : toolTarget)(askedOf(name, input)), isOwnCall(name, input) ? '' : serviceOf(name, input))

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
