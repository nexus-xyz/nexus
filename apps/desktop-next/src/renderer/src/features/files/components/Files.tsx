import { Suspense, useEffect, useRef, useState } from 'react'
import { FolderTree } from 'lucide-react'
import { ArrivalIndex } from '@/features/pdf'
import { useServerOf } from '@/models/sessions'
import { recallDrafts, setFilesView, useFilesView, useFileWatch } from '@/models/workbench/files'
import { offers } from '@/models/workbench/server'
import { cn } from '@/lib/cn'
import { EmptyState } from '@/ui'
import { useOpenOutside } from '../outside'
import { Browse } from './Browse'
import { Tabs } from './Tabs'
import { Viewer } from './Viewer'

/** Beside each other from this width on; else the tree or one file. */
const WIDE = 640

/** The session's folder: its tree, a search by name and by text, and the open files. */
export function Files({ session }: { session: string }) {
  if (!useServerOf(session) || !offers(session, 'workspace'))
    return <EmptyState className="h-full" icon={FolderTree} title="No files here" description="To see files here, update Nexus on the computer that runs this session." />
  return <Folder session={session} />
}

function Folder({ session }: { session: string }) {
  const { path, tabs } = useFilesView(session)
  const box = useRef<HTMLDivElement>(null)
  const [wide, setWide] = useState(false)
  const outside = useOpenOutside(session)
  useFileWatch(session)
  useEffect(() => recallDrafts(session), [session])

  useEffect(() => {
    const watch = new ResizeObserver(([entry]) => setWide(entry!.contentRect.width >= WIDE))
    watch.observe(box.current!)
    return () => watch.disconnect()
  }, [])

  // Beside the list where there is room: a strip above it would move the rows from under a double click.
  const strip = tabs.length > 0 && <Tabs session={session} />

  return (
    <div ref={box} data-files-pane className="flex h-full min-h-0 flex-col">
      <Suspense fallback={null}>
        <ArrivalIndex session={session} />
      </Suspense>
      {!wide && strip}
      <div className="flex min-h-0 flex-1">
        {(wide || !path) && (
          <div className={cn('flex min-h-0 flex-col', wide ? 'w-60 shrink-0 border-r border-border' : 'min-w-0 flex-1')}>
            <Browse session={session} />
          </div>
        )}
        {(wide || path) && (
          <div data-file-view className="flex min-h-0 min-w-0 flex-1 flex-col">
            {wide && strip}
            <div className="min-h-0 flex-1">
              {path ? <Viewer key={path} session={session} path={path} onBack={wide ? undefined : () => setFilesView(session, () => ({ path: undefined }))} outside={outside} /> : <EmptyState className="h-full" title="Open a file" description="Pick one from the list." />}
            </div>
          </div>
        )}
      </div>
    </div>
  )
}
