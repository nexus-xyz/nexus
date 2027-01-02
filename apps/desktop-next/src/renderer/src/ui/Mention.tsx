import { type ButtonHTMLAttributes, forwardRef, type ReactNode } from 'react'
import { FileText, Folder } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'

// A session, a file or a folder that a message names, as a pill in its line. The words stay the line's size; the pill
// only sets them apart. Hue only in a session's dot, which says how it stands.

/** How the named session stands: the colours of the sidebar's marks. `idle` also for one this app does not know. */
export type MentionTone = 'working' | 'waiting' | 'failed' | 'idle'

const DOT: Record<MentionTone, string> = { working: 'bg-working', waiting: 'bg-waiting', failed: 'bg-failed', idle: 'bg-faint' }

export const MentionDot = ({ tone, className }: { tone: MentionTone; className?: string }) => <span aria-hidden className={cn('size-1.5 shrink-0 rounded-full', DOT[tone], className)} />

export const MentionFileIcon = ({ folder }: { folder?: boolean }) => <Icon icon={folder ? Folder : FileText} size={12} className="shrink-0 text-icon" />

/** The pill's ground and shape. */
export const MENTION = 'inline-flex max-w-full items-center gap-1 rounded-full bg-selected px-1.5 align-bottom text-foreground'
/** A pill that does something when pressed. */
export const MENTION_PRESSES = 'focus-ring transition-state cursor-pointer text-left hover:bg-pressed'

type Props = { lead: ReactNode; children: ReactNode; className?: string } & Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'children'>

/** A pill with its mark first. With `onClick` it is a button. */
export const Mention = forwardRef<HTMLButtonElement, Props>(function Mention({ lead, children, className, onClick, ...rest }, ref) {
  const inside = (
    <>
      {lead}
      <span className="min-w-0 truncate">{children}</span>
    </>
  )
  if (!onClick) return <span className={cn(MENTION, className)} title={rest.title}>{inside}</span>
  return (
    <button ref={ref} type="button" className={cn(MENTION, MENTION_PRESSES, className)} onClick={onClick} {...rest}>
      {inside}
    </button>
  )
})
