import { type KeyboardEvent, useId, useState } from 'react'
import type { UseQueryResult } from '@tanstack/react-query'
import { ChevronDown } from 'lucide-react'
import type { Candidate } from '@shared/rest/projects'
import { PersonAvatar } from '@/features/faces'
import { Button, Icon, PickerList, PickerRow, Popover, PopoverContent, PopoverTrigger, SearchRow, Skeleton } from '@/ui'

const keyOf = ({ kind, id }: Candidate) => `${kind}:${id}`
const Face = ({ one, size = 20 }: { one: Candidate; size?: number }) => <PersonAvatar person={one.kind === 'team' ? undefined : one.id} name={one.name} square={one.kind === 'team'} size={size} />

/** Who else is in the project: one button that says who, and the list under it. */
export function PeoplePick({ query, picked, onToggle }: { query: UseQueryResult<Candidate[]>; picked: readonly Candidate[]; onToggle(one: Candidate): void }) {
  const has = picked.length > 0
  return (
    <Popover modal>
      <PopoverTrigger asChild>
        <Button variant="ghost" className="-ml-2.5 min-w-0" aria-label={has ? `People and teams: ${picked.map(({ name }) => name).join(', ')}` : 'Add people and teams'}>
          {has && (
            <span className="flex shrink-0 -space-x-1">
              {picked.slice(0, 4).map((one) => (
                <Face key={keyOf(one)} one={one} />
              ))}
            </span>
          )}
          <span className="truncate">{!has ? 'Add people' : picked.length === 1 ? picked[0]!.name : `${picked.length} added`}</span>
          <Icon icon={ChevronDown} size={14} className="shrink-0 text-icon" />
        </Button>
      </PopoverTrigger>
      <PopoverContent side="top" need={320} className="flex h-80 max-h-[var(--radix-popover-content-available-height)] flex-col overflow-hidden p-0">
        <List query={query} picked={picked} onToggle={onToggle} />
      </PopoverContent>
    </Popover>
  )
}

function List({ query, picked, onToggle }: { query: UseQueryResult<Candidate[]>; picked: readonly Candidate[]; onToggle(one: Candidate): void }) {
  const id = useId()
  const [search, setSearch] = useState('')
  const [at, setAt] = useState(0)
  // Owners and admins of the organization are in every project.
  const all = (query.data ?? []).filter(({ orgAdmin }) => !orgAdmin)
  const found = all.filter(({ name, detail }) => `${name} ${detail}`.toLowerCase().includes(search.trim().toLowerCase()))
  const active = Math.min(at, found.length - 1)
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return
    if (event.key === 'ArrowDown') setAt(found.length ? (active + 1) % found.length : 0)
    else if (event.key === 'ArrowUp') setAt(found.length ? (active + found.length - 1) % found.length : 0)
    else if (event.key === 'Enter' && !event.metaKey && !event.ctrlKey) found[active] && onToggle(found[active])
    else return
    event.preventDefault()
    document.getElementById(`${id}-${Math.min(found.length - 1, Math.max(0, active + (event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0)))}`)?.scrollIntoView({ block: 'nearest' })
  }
  return (
    <>
      <SearchRow autoFocus role="combobox" aria-expanded aria-controls={id} aria-activedescendant={found[active] ? `${id}-${active}` : undefined} aria-label="Search people and teams" placeholder="Search people and teams" value={search} onKeyDown={press} onChange={(event) => (setSearch(event.target.value), setAt(0))} />
      <PickerList id={id} aria-label="People and teams" aria-multiselectable className="flex-1">
        {query.isPending ? (
          <div role="status" aria-label="Loading people and teams" className="flex flex-col gap-3 p-2">
            <Skeleton width="60%" />
            <Skeleton width="45%" />
          </div>
        ) : query.isError ? (
          <div className="flex items-center gap-2 px-2 py-1.5 text-sm text-muted-foreground">
            <span role="alert" className="min-w-0 flex-1">
              Couldn&apos;t load the list.
            </span>
            <Button size="sm" onClick={() => void query.refetch()}>
              Try again
            </Button>
          </div>
        ) : found.length === 0 ? (
          <p className="px-2 py-1.5 text-sm break-words text-muted-foreground">{all.length ? 'Nothing matches.' : 'No one else to add.'}</p>
        ) : (
          found.map((one, index) => (
            <PickerRow
              key={keyOf(one)}
              id={`${id}-${index}`}
              mark={<Face one={one} size={16} />}
              label={one.name}
              detail={one.detail}
              checked={picked.some((it) => keyOf(it) === keyOf(one))}
              active={index === active}
              onPointerMove={() => index !== active && setAt(index)}
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => onToggle(one)}
            />
          ))
        )}
      </PickerList>
    </>
  )
}
