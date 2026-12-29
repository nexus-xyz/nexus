import { Quote, X } from 'lucide-react'
import { dropReplies, type Reply } from '@/models/drafts'
import { Icon, IconButton } from '@/ui'

/** The passages that go with the next message, each with the reply to it. */
export function Replies({ draft, replies }: { draft: string; replies: readonly Reply[] }) {
  return (
    <ul aria-label="Replies to send" className="scroll-y flex max-h-32 flex-col gap-1 px-3 pt-3">
      {replies.map((one) => {
        const quote = one.quote.split(/\s+/).join(' ').trim()
        return (
          <li key={one.id} className="flex items-center gap-2 rounded-control bg-well py-1 pr-1 pl-2.5 text-sm">
            <Icon icon={Quote} size={13} className="shrink-0 text-faint" />
            <span title={quote} className="max-w-1/2 min-w-0 fade-end text-muted-foreground">{quote}</span>
            <span title={one.text} className="min-w-0 flex-1 fade-end text-foreground">{one.text}</span>
            <IconButton icon={X} label="Remove this reply" size="sm" onClick={() => dropReplies(draft, [one])} />
          </li>
        )
      })}
    </ul>
  )
}
