import { useEffect, useMemo, useRef, useState } from 'react'
import { RotateCw, TextSearch } from 'lucide-react'
import { ALL_FILES, FIRST_FILES, openFile, reloadFiles, setFilesView, useFileList, useFilesView, useFileStatus, useTextSearch } from '@/models/workbench/files'
import { isProjectPlace } from '@/models/workbench/place'
import { sayError } from '@/models/workbench/server'
import { cn } from '@/lib/cn'
import { Button, EmptyState, IconButton, SearchField, Skeleton } from '@/ui'
import { changedFolders, filteredRows, rowsOf, treeOf, withDeleted } from '../tree'
import { Tree } from './Tree'

/** The folder's tree, with a field that filters it by name or searches in the text of every file. */
export function Browse({ session, title }: { session: string; title?: string }) {
  const { query, by, all, expanded, path } = useFilesView(session)
  const list = useFileList(session, all)
  const status = useFileStatus(session)
  const entries = useMemo(() => withDeleted(list.data?.entries ?? [], status.data), [list.data, status.data])
  const tree = useMemo(() => treeOf(entries), [entries])
  const filter = by === 'name' ? query.trim() : ''
  const rows = useMemo(() => (filter ? filteredRows(entries, filter) : rowsOf(tree, expanded)), [entries, tree, expanded, filter])
  const folders = useMemo(() => changedFolders(status.data), [status.data])
  const field = useRef<HTMLInputElement>(null)

  const buttons = (
    <>
      {/* The engine searches the text of a session's folder only. */}
      {!isProjectPlace(session) && <IconButton
        size="sm"
        icon={TextSearch}
        label={by === 'name' ? 'Search in the text of files' : 'Find files by name'}
        aria-pressed={by === 'text'}
        active={by === 'text'}
        onClick={() => {
          setFilesView(session, () => ({ by: by === 'name' ? 'text' : 'name' }))
          field.current?.focus()
          field.current?.select()
        }}
      />}
      <IconButton size="sm" icon={RotateCw} label="Refresh" onClick={() => void reloadFiles(session)} />
    </>
  )

  const body = () => {
    if (list.isPending)
      return (
        <div className="flex flex-col gap-2 p-3" aria-busy aria-label="Loading the folder">
          <Skeleton width="60%" />
          <Skeleton width="80%" />
          <Skeleton width="45%" />
        </div>
      )
    if (list.error) return <EmptyState className="h-full" title="Couldn't load the folder" description={sayError(list.error)} action={<Button onClick={() => void list.refetch()}>Try again</Button>} />
    if (query && by === 'text') return <TextMatches session={session} query={query} />
    if (filter && !rows.length) return <EmptyState className="h-full" title="No files match" />
    if (!rows.length) return <EmptyState className="h-full" title="This folder is empty" />
    return (
      <Tree
        key={filter ? 'found' : 'all'}
        session={session}
        folders={folders}
        rows={rows}
        selected={path}
        status={status.data}
        onToggle={(folder) => !filter && setFilesView(session, (view) => ({ expanded: { ...view.expanded, [folder]: !view.expanded[folder] } }))}
        onOpen={(file, pin) => openFile(session, file, { pin })}
      />
    )
  }

  return (
    <>
      {title && (
        <div className="flex h-head shrink-0 items-center gap-1 pr-2 pl-3">
          <h2 className="min-w-0 flex-1 truncate text-sm font-medium">{title}</h2>
          {buttons}
        </div>
      )}
      <div className={cn('flex shrink-0 items-center gap-1 px-2 pb-1.5', !title && 'pt-2')}>
        <SearchField
          ref={field}
          id="files-filter"
          aria-label={by === 'name' ? 'Filter files' : 'Search in files'}
          placeholder={by === 'name' ? 'Filter files' : 'Search in files'}
          value={query}
          onChange={(e) => setFilesView(session, () => ({ query: e.target.value }))}
          onKeyDown={(e) => {
            if (e.key !== 'Escape' || !query) return
            e.stopPropagation()
            setFilesView(session, () => ({ query: '' }))
          }}
          className="min-w-0 flex-1"
        />
        {!title && buttons}
      </div>
      <div className="min-h-0 flex-1">{body()}</div>
      {list.data?.more && (
        <div className="flex shrink-0 items-center gap-2 border-t border-border px-3 py-1 text-xs text-muted-foreground">
          <span className="min-w-0 flex-1">
            {all ? `Showing the first ${ALL_FILES.toLocaleString('en-US')} files. The folder has more` : `Showing the first ${FIRST_FILES.toLocaleString('en-US')} files`}
          </span>
          {!all && (
            <Button size="sm" onClick={() => setFilesView(session, () => ({ all: true }))}>
              Show all
            </Button>
          )}
        </div>
      )}
    </>
  )
}

const line = 'transition-state block w-full px-3 py-1 text-left hover:bg-hover'

function TextMatches({ session, query }: { session: string; query: string }) {
  const [asked, setAsked] = useState(query)
  useEffect(() => {
    const later = setTimeout(() => setAsked(query), 250)
    return () => clearTimeout(later)
  }, [query])
  const found = useTextSearch(session, asked)
  if (found.isPending)
    return (
      <p className="p-3 text-xs text-muted-foreground" aria-busy>
        Searching…
      </p>
    )
  if (found.error) return <EmptyState className="h-full" title="The search failed" description={sayError(found.error)} />
  const { matches, more } = found.data
  if (!matches.length) return <EmptyState className="h-full" title="No matches" />
  const digits = String(Math.max(...matches.map((match) => match.line ?? 0))).length
  return (
    <ul className="scroll-y h-full overflow-y-auto py-1">
      {matches.map((match, i) => (
        <li key={`${match.path}:${match.line}`}>
          {matches[i - 1]?.path !== match.path && <p className="truncate px-3 pt-2 pb-0.5 text-xs font-medium" title={match.path}>{match.path}</p>}
          <button type="button" title={match.text ? (match.line ? `${match.line}: ${match.text}` : match.text) : undefined} onClick={() => openFile(session, match.path, { line: match.line ?? undefined })} className={cn(line, 'truncate font-mono text-xs')}>
            <span className="mr-2 inline-block text-right text-muted-foreground" style={{ width: `${digits}ch` }}>
              {match.line}
            </span>
            {match.mark && match.text ? (
              <>
                {match.text.slice(0, match.mark.start)}
                <mark className="rounded-xs bg-warning/30 text-foreground">{match.text.slice(match.mark.start, match.mark.start + match.mark.length)}</mark>
                {match.text.slice(match.mark.start + match.mark.length)}
              </>
            ) : (
              match.text
            )}
          </button>
        </li>
      ))}
      {more && (
        <li className="px-3 py-1">
          <Button size="sm" disabled={found.isFetchingNextPage} onClick={() => void found.fetchNextPage()}>
            More matches
          </Button>
        </li>
      )}
    </ul>
  )
}
