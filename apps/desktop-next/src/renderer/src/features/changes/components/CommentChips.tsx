import { MessageSquare, X } from 'lucide-react'
import { removeComments, useComments } from '@/models/workbench/comments'
import { Icon, IconButton, Tooltip } from '@/ui'

/** The comments on diff lines that go with the next message. */
export function CommentChips({ session }: { session: string }) {
  const comments = useComments(session)
  if (comments.length === 0) return null
  return (
    <ul aria-label="Comments for your next message" className="flex flex-wrap gap-1.5">
      {comments.map(({ id, path, range, text }) => (
        <li key={id} className="flex h-7 max-w-full items-center gap-1.5 rounded-md bg-card pr-1 pl-2 text-xs ring-1 ring-ring-control">
          <Icon icon={MessageSquare} size={12} className="text-icon" />
          <Tooltip label={text}>
            <span tabIndex={0} className="min-w-0 truncate">
              {path.slice(path.lastIndexOf('/') + 1)}, {range}: <span className="text-muted-foreground">{text}</span>
            </span>
          </Tooltip>
          <IconButton size="sm" icon={X} label="Remove comment" tooltip={false} onClick={() => removeComments(session, [id])} />
        </li>
      ))}
    </ul>
  )
}
