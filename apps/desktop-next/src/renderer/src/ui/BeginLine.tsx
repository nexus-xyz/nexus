import type { ReactNode } from 'react'
import { CircleAlert, Info } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'
import { BreathingMark, DotStrip } from './live'

interface Props {
  tone: 'coming' | 'failed' | 'asks'
  text: ReactNode
  detail?: ReactNode
  /** At the end of the line, such as how long it takes. */
  after?: ReactNode
  /** Buttons. */
  children?: ReactNode
  /** Under the line. */
  below?: ReactNode
}
/** Under the first message of a session that has not begun: how far it is. It is the card that the first step comes in later, and its words stand where a step has them. */
export const BeginLine = ({ tone, text, detail, after, children, below }: Props) => (
  <div role={tone === 'failed' ? 'alert' : 'status'} data-begins className="flex items-start gap-3 rounded-lg bg-well p-1 pl-3.5 shadow-panel">
    <span className="flex h-9 w-4 shrink-0 items-center justify-center">{tone === 'coming' ? <BreathingMark size={18} /> : <Icon icon={tone === 'failed' ? CircleAlert : Info} size={15} className={tone === 'failed' ? 'text-destructive' : 'text-icon'} />}</span>
    <div className="min-w-0 flex-1 text-sm leading-5">
      <div className="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-1">
        <span className={cn('min-w-0 break-words', tone === 'coming' ? 'shimmer' : 'text-foreground')}>{text}</span>
        {detail && <span className="min-w-0 text-sm break-words text-muted-foreground">{detail}</span>}
        {after}
        {children && <span className="flex shrink-0 items-center gap-1">{children}</span>}
      </div>
      {/* While it starts, a strip of dots runs under the words, as wide as a short line. */}
      {tone === 'coming' && <DotStrip className="-mt-1 mb-1.5" />}
      {below}
    </div>
  </div>
)
