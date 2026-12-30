import { ChevronDown } from 'lucide-react'
import { type KeyboardEvent, useEffect, useId, useRef, useState } from 'react'
import type { FilmState } from '@shared/contract'
import { filmGroups, findFilms, projectLabel } from '@/models/film/films'
import { failed } from '@/models/notices'
import { useProject, useSessionRow } from '@/models/sessions'
import { call } from '@/services/platform'
import { Button, Icon, PickerLabel, PickerList, PickerRow, Popover, PopoverContent, PopoverTrigger, SearchRow } from '@/ui'
import { show } from './Versions'

export function openFilm({ session, project, open, showing, asking }: FilmState, next: { project: string; composition?: string }) {
  // The open film plays on. From an old version, it goes back to the current one.
  if (!asking && next.project === project && (!next.composition || next.composition === open?.id)) {
    if (showing) show(session, null)
    return
  }
  void call('app.film.choose', { session, ...next }).catch(failed("Couldn't open the film"))
}

/** Every film of every project in the session's folder. */
export function Films({ state }: { state: FilmState }) {
  const { session, projects, project, open, asking } = state
  const [shown, setShown] = useState(false)
  const root = useProject(useSessionRow(session)?.project)?.name
  const at = projects.find(({ path }) => path === (asking?.project ?? project))
  const name = asking ? asking.composition ?? (at && projectLabel(at, root)) : open?.id
  return (
    <Popover open={shown} onOpenChange={(next) => {
      setShown(next)
      // A project made since the last look.
      if (next) void call('app.film.look', { session }).catch(() => {})
    }}>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost" className="min-w-0 shrink! px-1.5!">
          <span className="truncate">{name ?? 'Choose a film'}</span><Icon icon={ChevronDown} size={14} />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="flex max-h-[min(28rem,var(--radix-popover-content-available-height))] w-80 max-w-(--radix-popover-content-available-width) flex-col overflow-hidden p-0">
        <FilmList state={state} root={root} close={() => setShown(false)} />
      </PopoverContent>
    </Popover>
  )
}

export function FilmList({ state, root, close }: { state: FilmState; root?: string; close(): void }) {
  const id = useId()
  const [search, setSearch] = useState('')
  const [picked, pick] = useState<string>()
  const list = useRef<HTMLDivElement>(null)
  const { project, open, asking } = state
  const groups = findFilms(filmGroups(state, root), search)
  const rows = groups.flatMap(({ path, films }) => (films ?? [undefined]).map((film) => ({ key: JSON.stringify([path, film]), path, film })))
  // The list can grow while it is open, so the active row goes by its name and not by its place.
  const active = Math.max(0, rows.findIndex(({ key }) => key === picked))
  useEffect(() => void list.current?.querySelector('[data-active]')?.scrollIntoView({ block: 'nearest' }), [active, rows.length])
  const choose = (row = rows[active]) => {
    if (!row) return
    close()
    openFilm(state, { project: row.path, composition: row.film })
  }
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    if (step) pick(rows[(active + step + rows.length) % rows.length]?.key)
    else if (event.key === 'Enter') choose()
    else return
    event.preventDefault()
  }
  let index = -1
  return (
    <>
      <SearchRow autoFocus role="combobox" aria-expanded aria-controls={id} aria-activedescendant={rows[active] ? `${id}-${active}` : undefined}
        aria-label="Search films" placeholder="Search films" value={search} onKeyDown={press}
        onChange={(event) => {
          setSearch(event.target.value)
          pick(undefined)
        }} />
      <PickerList ref={list} id={id} aria-label="Films" className="flex-1">
        {!rows.length && <p className="px-2 py-1.5 text-sm break-words text-muted-foreground">No film matches “{search.trim()}”</p>}
        {groups.map(({ path, label, films }) => (
          <div key={path} role="group" aria-label={label}>
            <PickerLabel className="truncate">{label}</PickerLabel>
            {(films ?? [undefined]).map((film) => {
              const row = rows[++index]!
              const place = index
              return (
                <PickerRow key={row.key} id={`${id}-${place}`} label={film ?? 'Show the films in this project'} active={place === active}
                  checked={!asking && path === project && !!film && film === open?.id}
                  onPointerMove={() => place !== active && pick(row.key)} onPointerDown={(event) => event.preventDefault()} onClick={() => choose(row)} />
              )
            })}
          </div>
        ))}
      </PickerList>
    </>
  )
}
