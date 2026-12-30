import { useLayoutEffect, useRef } from 'react'
import { useQuery } from '@tanstack/react-query'
import { cn } from '@/lib/cn'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import { addLogs } from './web'

/** What the page wrote to its console, under the page. */
export function Console({ session, url, apart }: { session: string; url: string; apart: boolean }) {
  const { data } = useQuery({ queryKey: ['web', session, 'console', url], queryFn: () => call('app.web.console', { session }), refetchInterval: 1_000, gcTime: 0 })
  const logs = data ?? []
  const log = useRef<HTMLDivElement>(null)
  const follow = useRef(true)
  useLayoutEffect(() => {
    const box = log.current
    if (box && follow.current) box.scrollTop = box.scrollHeight
  }, [data])
  return (
    <section aria-label="Console" className="flex h-40 shrink-0 flex-col border-t border-border">
      <div className="flex shrink-0 items-center gap-2 px-3 py-1">
        <h3 className="flex-1 text-xs text-muted-foreground">Console</h3>
        {!apart && (
          <Button size="sm" variant="ghost" disabled={!logs.length} onClick={() => addLogs(session, url, logs)}>
            Add to message
          </Button>
        )}
      </div>
      <div
        ref={log}
        onScroll={({ currentTarget: box }) => {
          follow.current = box.scrollHeight - box.scrollTop - box.clientHeight < 2
        }}
        className="scroll-y selectable min-h-0 flex-1 overflow-y-auto px-3 pb-2 font-mono text-xs"
      >
        {logs.length === 0 ? (
          <p className="text-muted-foreground">Nothing yet.</p>
        ) : (
          logs.map((log, at) => (
            <p key={at} className={cn('break-words whitespace-pre-wrap', log.level === 'error' && 'text-destructive', log.level === 'warning' && 'text-waiting')}>
              {log.text}
            </p>
          ))
        )}
      </div>
    </section>
  )
}
