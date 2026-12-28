import { useState } from 'react'
import type { UseQueryResult } from '@tanstack/react-query'
import { Button, Checkbox, SearchField, Skeleton } from '@/ui'

interface Item {
  key: string
  name: string
  detail?: string
}

/** Pick some of a list that is read from Gateway. The search shows once the list is long. */
export function Checklist<T extends Item>({ label, query, rows, picked, onToggle, empty }: { label: string; query: UseQueryResult; rows: readonly T[]; picked: readonly string[]; onToggle(row: T): void; empty: string }) {
  const [search, setSearch] = useState('')
  const found = rows.filter(({ name, detail }) => `${name} ${detail ?? ''}`.toLowerCase().includes(search.trim().toLowerCase()))
  return (
    <fieldset className="flex min-w-0 flex-col gap-1.5">
      <legend className="mb-1.5 text-sm font-medium">
        {label} {picked.length > 0 && <span className="font-normal text-muted-foreground">· {picked.length} picked</span>}
      </legend>
      {rows.length > 6 && <SearchField aria-label={`Search ${label.toLowerCase()}`} placeholder="Search" value={search} onChange={(event) => setSearch(event.target.value)} />}
      <div className="scroll-y max-h-44 rounded-control p-1 ring-1 ring-ring-control ring-inset">
        {query.isPending ? (
          <div role="status" aria-label={`Loading ${label.toLowerCase()}`} className="flex flex-col gap-2 p-2">
            <Skeleton width="60%" />
            <Skeleton width="45%" />
          </div>
        ) : query.isError ? (
          <div className="flex items-center gap-2 p-2 text-sm text-destructive">
            <span className="min-w-0 flex-1">Couldn&apos;t load the list. {query.error?.message}</span>
            <Button size="sm" onClick={() => void query.refetch()}>
              Try again
            </Button>
          </div>
        ) : found.length === 0 ? (
          <p className="p-2 text-sm text-muted-foreground">{rows.length ? 'Nothing matches.' : empty}</p>
        ) : (
          found.map((row) => (
            <label key={row.key} className="flex min-h-8 items-center gap-2 rounded-sm px-2 text-sm hover:bg-hover">
              <Checkbox checked={picked.includes(row.key)} onCheckedChange={() => onToggle(row)} label={row.name} />
              <span className="min-w-0 truncate">{row.name}</span>
              {row.detail && <span className="min-w-0 flex-1 truncate text-muted-foreground">{row.detail}</span>}
            </label>
          ))
        )}
      </div>
    </fieldset>
  )
}
