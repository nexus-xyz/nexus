import { MessageSquare } from 'lucide-react'
import { Button } from '@/ui'
import { openOnes, type Thread } from './threads'

/** Opens the comments, and says how many wait. */
export function CommentsButton({ threads, open, onOpen }: { threads: readonly Thread[]; open: boolean; onOpen(open: boolean): void }) {
  const waiting = openOnes(threads).length
  const says = waiting === 0 ? 'Comments' : waiting === 1 ? '1 open comment' : `${waiting} open comments`
  return (
    <Button size="sm" variant="ghost" icon={MessageSquare} aria-label={says} title={says} aria-pressed={open} className={open ? 'bg-selected' : undefined} onClick={() => onOpen(!open)}>
      {waiting > 0 && <span className="tabular-nums">{waiting}</span>}
    </Button>
  )
}
