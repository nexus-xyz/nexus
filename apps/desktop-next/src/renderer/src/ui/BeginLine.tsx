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
/** Under the first message of a session that has not begun: how far it is. Later the agent's own line stands there, as high as this. */
export const BeginLine = ({ tone, text, detail, after, children, below }: Props) => (
  <div role={tone === 'failed' ? 'alert' : 'status'} data-begins className="flex items-start gap-2">
    <span className="-ml-5 flex h-7 w-3 shrink-0 items-center justify-center">{tone === 'coming' ? <BreathingMark size={18} /> : <Icon icon={tone === 'failed' ? CircleAlert : Info} size={14} className={tone === 'failed' ? 'text-destructive' : 'text-muted-foreground'} />}</span>
    <div className="min-w-0 flex-1">
      <div className="flex min-h-7 flex-wrap items-center gap-x-3 gap-y-1">
        <span className={cn('min-w-0 break-words', tone === 'coming' ? 'shimmer' : 'text-foreground')}>{text}</span>
        {detail && <span className="min-w-0 text-sm break-words text-muted-foreground">{detail}</span>}
        {after}
        {children && <span className="flex shrink-0 items-center gap-1">{children}</span>}
      </div>
      {/* While it starts, a strip of dots runs under the words, as wide as a short line. */}
      {tone === 'coming' && <DotStrip className="-mt-0.5" />}
      {below}
    </div>
  </div>
)
