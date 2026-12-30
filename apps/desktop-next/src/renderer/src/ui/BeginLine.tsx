import type { ReactNode } from 'react'
import { Bot, CircleAlert, Info, type LucideIcon } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'
import { RunMark } from './RunMark'

interface Props {
  tone: 'coming' | 'failed' | 'asks'
  text: ReactNode
  /** What it is that comes, when that is not an agent. */
  icon?: LucideIcon
  detail?: ReactNode
  /** At the end of the line, such as how long it takes. */
  after?: ReactNode
  /** Buttons. */
  children?: ReactNode
  /** Under the line. */
  below?: ReactNode
}
/** Under the first message of a session that has not begun: how far it is. It is the card that the first step comes in later, and its words stand where a step has them. */
export const BeginLine = ({ tone, text, icon = Bot, detail, after, children, below }: Props) => (
  <div role={tone === 'failed' ? 'alert' : 'status'} data-begins className="flex items-start gap-3 rounded-lg bg-well p-1 pl-3.5 shadow-panel">
    <span className="flex h-9 w-4 shrink-0 items-center justify-center">
      <Icon icon={tone === 'coming' ? icon : tone === 'failed' ? CircleAlert : Info} size={15} className={tone === 'failed' ? 'text-destructive' : 'text-icon'} />
    </span>
    <div className="min-w-0 flex-1 text-sm leading-5">
      <div className="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-1">
        <span className={cn('min-w-0 break-words', tone === 'coming' ? 'shimmer' : 'text-foreground')}>{text}</span>
        {detail && <span className="min-w-0 text-sm break-words text-muted-foreground">{detail}</span>}
        {after}
        {children && <span className="flex shrink-0 items-center gap-1">{children}</span>}
      </div>
      {below}
    </div>
    {tone === 'coming' && (
      <span className="mr-[33px] flex h-9 shrink-0 items-center">
        <RunMark run="running" />
      </span>
    )}
  </div>
)
