import { Suspense, useEffect, useState } from 'react'
import { tools } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { holdTool, takeOver } from '@/models/workbench/detach'
import { platform } from '@/services/platform'
import { Button, EmptyState, Spinner, ViewBar } from '@/ui'

/** One tool of a session, with the whole window to itself. */
export function ToolWindow({ session, tool }: { session: string; tool: string }) {
  const row = useSessionRow(session)
  const found = tools.get(tool)
  const [ready, setReady] = useState(false)
  const { has, os } = platform()
  useEffect(() => {
    takeOver(session, tool)
    // The tool draws after it has what was left for it.
    queueMicrotask(() => setReady(true))
    return holdTool(session, tool)
  }, [session, tool])
  const title = `${found?.label ?? 'Tool'}${row ? ` · ${row.title}` : ''}`
  useEffect(() => {
    document.title = title
  }, [title])
  const Tool = found?.component

  return (
    <div className="flex h-full min-h-0 w-full flex-col" style={{ '--bar-lead': has.ownTitleBar && os === 'mac' ? '66px' : '0px', '--spacing-bar': '36px' } as React.CSSProperties}>
      <ViewBar border>
        <span className="min-w-0 flex-1 truncate text-sm font-medium">{title}</span>
        {has.newWindow && (
          <Button size="sm" variant="ghost" className="no-drag" onClick={() => window.close()}>
            Close window
          </Button>
        )}
      </ViewBar>
      <div className="min-h-0 flex-1">
        {!row ? (
          <EmptyState className="animate-wait h-full" icon={undefined} title="Loading the session" description="It may have been deleted, or its computer may be asleep." action={<Spinner size={16} />} />
        ) : (
          ready && <Suspense>{Tool && <Tool session={session} />}</Suspense>
        )}
      </div>
    </div>
  )
}
