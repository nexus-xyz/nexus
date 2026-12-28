import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { ExternalLink } from 'lucide-react'
import { sayError } from '@/models/workbench/server'
import { call } from '@/services/platform'
import { now } from '@/services/core'
import { age } from '@/lib/format'
import { Badge, Button, Chevron, IconButton, Textarea } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { changeThread } from './act'
import type { Thread } from './details'

/** The review comments on lines: open ones first, resolved ones folded, with reply and resolve. */
export function Threads({ session, url, threads, reload }: { session: string; url: string; threads: Thread[]; reload(): Promise<unknown> }) {
  const sorted = [...threads].sort((a, b) => Number(a.resolved) - Number(b.resolved))
  return (
    <ul className="flex flex-col gap-2">
      {sorted.map((thread) => (
        <One key={thread.id} session={session} url={url} thread={thread} reload={reload} />
      ))}
    </ul>
  )
}

function One({ session, url, thread, reload }: { session: string; url: string; thread: Thread; reload(): Promise<unknown> }) {
  const [folded, setFolded] = useState<boolean>()
  const [reply, setReply] = useState('')
  const open = !(folded ?? thread.resolved)
  const write = useMutation({
    mutationFn: async (what: 'reply' | 'resolve' | 'reopen') => {
      await changeThread(session, url, thread.id, what, reply.trim())
      if (what === 'reply') setReply('')
      else setFolded(undefined)
      await reload()
    },
    // One with no clear end may be there: the page says so.
    onError: () => void reload(),
  })
  const where = thread.path ? `${thread.path}${thread.line ? `:${thread.line}` : ''}` : 'Pull request'
  return (
    <li className="rounded-md ring-1 ring-border">
      <button type="button" aria-expanded={open} onClick={() => setFolded(open)} className="focus-ring flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs">
        <Chevron open={open} className="text-faint" />
        <span className="min-w-0 flex-1 truncate font-mono">{where}</span>
        {thread.outdated && <Badge>Outdated</Badge>}
        {thread.resolved && <Badge tone="success">Resolved</Badge>}
      </button>
      {open && (
        <div className="flex flex-col gap-2 px-3 pb-3">
          {thread.comments.map((comment) => (
            <article key={comment.id} className="flex flex-col gap-0.5">
              <p className="flex items-center gap-1 text-xs text-muted-foreground">
                <span className="font-medium text-foreground">{comment.author}</span>
                {comment.at && <>· {age(Date.parse(comment.at), now())}</>}
                {comment.url && <IconButton size="sm" icon={ExternalLink} label="Open this comment on GitHub" onClick={() => void call('app.openExternal', { url: comment.url! })} />}
              </p>
              <div className="selectable">
                <Markdown text={comment.body} />
              </div>
            </article>
          ))}
          {thread.canReply && <Textarea aria-label={`Reply on ${where}`} placeholder="Reply…" rows={2} maxLength={4000} value={reply} onChange={(e) => setReply(e.target.value)} />}
          <div className="flex justify-end gap-2">
            {(thread.resolved ? thread.canUnresolve : thread.canResolve) && (
              <Button size="sm" variant="ghost" disabled={write.isPending} onClick={() => write.mutate(thread.resolved ? 'reopen' : 'resolve')}>
                {thread.resolved ? 'Reopen' : 'Resolve'}
              </Button>
            )}
            {thread.canReply && (
              <Button size="sm" disabled={!reply.trim() || write.isPending} onClick={() => write.mutate('reply')}>
                Reply
              </Button>
            )}
          </div>
          {write.error && (
            <p role="alert" className="selectable text-xs whitespace-pre-wrap text-destructive">
              {sayError(write.error)}
            </p>
          )}
        </div>
      )}
    </li>
  )
}
