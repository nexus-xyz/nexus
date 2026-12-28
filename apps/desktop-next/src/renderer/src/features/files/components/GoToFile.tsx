import { useMemo, useState } from 'react'
import type { OverlayProps } from '@/models/registry'
import { enterIde } from '@/models/ide'
import { openTool } from '@/models/pane'
import { isProjectPlace } from '@/models/workbench/place'
import { focusFile, openFile, setFilesView, useFileList, useFilesView, useFileStatus } from '@/models/workbench/files'
import { sayError } from '@/models/workbench/server'
import { Dialog, Highlight, SearchField, Skeleton } from '@/ui'
import { byName, recentFirst } from '../tree'

declare module '@/models/registry' {
  interface Overlays {
    'go-to-file': { session: string }
  }
}

/** How many rows are drawn: more is for typing more of the name. */
const SHOWN = 50

/** Opens a file of the session's folder by its name: what was closed lately and what changed come first. */
export function GoToFile({ session, close }: OverlayProps<'go-to-file'>) {
  const [query, setQuery] = useState('')
  const [at, setAt] = useState(0)
  const { all, closed } = useFilesView(session)
  const list = useFileList(session, all)
  const status = useFileStatus(session).data
  const { rows, total } = useMemo(() => {
    const found = byName(list.data?.entries ?? [], query, Infinity).paths
    if (query) return { rows: found.slice(0, SHOWN).map((path) => ({ path, why: '' })), total: found.length }
    const changed = [...(status ?? [])].filter(([, what]) => what !== 'deleted').map(([path]) => path)
    return { rows: recentFirst(found, closed, changed).slice(0, SHOWN), total: found.length }
  }, [list.data, status, closed, query])
  const picked = Math.min(at, rows.length - 1)
  const open = (path: string) => {
    close()
    setFilesView(session, () => ({ by: 'name', query: '' }))
    if (isProjectPlace(session)) enterIde(session)
    else openTool(session, 'files')
    openFile(session, path, { pin: true })
    focusFile(path)
  }

  return (
    <Dialog open onOpenChange={(next) => !next && close()} title="Go to file" className="w-[min(560px,calc(100vw-32px))]">
      <SearchField
        autoFocus
        role="combobox"
        aria-label="File name"
        aria-expanded
        aria-controls="go-to-file-rows"
        aria-activedescendant={rows.length ? `go-to-file-${picked}` : undefined}
        placeholder="Go to file, recent first"
        value={query}
        onChange={(e) => (setQuery(e.target.value), setAt(0))}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.nativeEvent.isComposing && rows[picked]) open(rows[picked].path)
          else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') setAt((picked + (e.key === 'ArrowDown' ? 1 : rows.length - 1)) % (rows.length || 1))
          else return
          e.preventDefault()
        }}
      />
      <div className="h-80 min-h-0">
        {list.isPending ? (
          <div className="flex flex-col gap-2 py-2" aria-busy aria-label="Loading the folder">
            <Skeleton width="60%" />
            <Skeleton width="80%" />
          </div>
        ) : list.error ? (
          <p role="alert" className="text-sm text-destructive">
            {sayError(list.error)}
          </p>
        ) : !rows.length ? (
          <p className="py-2 text-sm text-muted-foreground">{query ? 'No files match' : 'This folder is empty'}</p>
        ) : (
          <ul id="go-to-file-rows" role="listbox" aria-label="Files" className="scroll-y relative isolate h-full overflow-y-auto">
            <Highlight of='[aria-selected="true"]' className="highlight-quick" />
            {rows.map(({ path, why }, i) => (
              <li
                key={path}
                id={`go-to-file-${i}`}
                role="option"
                aria-selected={i === picked}
                title={path}
                ref={i === picked ? (row) => row?.scrollIntoView({ block: 'nearest' }) : undefined}
                onPointerMove={() => setAt(i)}
                onClick={() => open(path)}
                className="flex cursor-pointer items-baseline gap-2 rounded-control px-2 py-1.5"
              >
                <span className="shrink-0 text-sm">{path.slice(path.lastIndexOf('/') + 1)}</span>
                <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">{path.slice(0, Math.max(path.lastIndexOf('/'), 0))}</span>
                {why && <span className="shrink-0 text-xs text-muted-foreground">{why}</span>}
              </li>
            ))}
            {total > rows.length && <li role="presentation" className="px-2 py-1 text-xs text-muted-foreground">{total - rows.length} more. Keep typing to narrow the list.</li>}
          </ul>
        )}
      </div>
    </Dialog>
  )
}
