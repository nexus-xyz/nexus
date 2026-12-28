import { ChevronsUpDown } from 'lucide-react'
import { type KeyboardEvent, useEffect, useId, useRef, useState } from 'react'
import { Button, Icon, PickerList, PickerRow, Popover, PopoverContent, PopoverTrigger, SearchRow } from '@/ui'
import type { Team } from '@shared/rest/teams'
import { findTeams, needsTeamSearch, teamChoices, teamSummary, toggleTeam, type TeamChoice } from './connectorTeams'

/** The organization's teams: several at once, with a search when there are many. */
export function TeamPick({ name, teams, saved, picked, onChange, disabled }: { name: string; teams: readonly Team[]; /** What is saved now: a deleted team in it can be taken back until the save. */ saved: readonly string[]; picked: readonly string[]; onChange(next: string[]): void; disabled?: boolean }) {
  const summary = teamSummary(picked, teams)
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button size="sm" variant="secondary" disabled={disabled} aria-label={`Teams that can use ${name}: ${summary}`} className="max-w-64 justify-between gap-2">
          <span className="min-w-0 truncate">{summary}</span>
          <Icon icon={ChevronsUpDown} size={13} className="shrink-0 text-icon" />
        </Button>
      </PopoverTrigger>
      <PopoverContent className="flex max-h-(--radix-popover-content-available-height) w-64 max-w-(--radix-popover-content-available-width) flex-col overflow-hidden p-0">
        <TeamList name={name} teams={teams} saved={saved} picked={picked} onChange={onChange} />
      </PopoverContent>
    </Popover>
  )
}

function TeamList({ name, teams, saved, picked, onChange }: { name: string; teams: readonly Team[]; saved: readonly string[]; picked: readonly string[]; onChange(next: string[]): void }) {
  const id = useId()
  const [search, setSearch] = useState('')
  const [at, setAt] = useState(0)
  const list = useRef<HTMLDivElement>(null)
  const choices = teamChoices(teams, [...saved, ...picked])
  const searchable = needsTeamSearch(choices.length)
  const shown = findTeams(choices, search)
  const active = Math.min(at, shown.length - 1)
  useEffect(() => void list.current?.querySelector('[data-active]')?.scrollIntoView({ block: 'nearest' }), [active, shown.length])
  const toggle = (choice: TeamChoice) => onChange(toggleTeam(picked, choice.slug))
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return
    if (event.key === 'ArrowDown') setAt(shown.length ? (active + 1) % shown.length : 0)
    else if (event.key === 'ArrowUp') setAt(shown.length ? (active + shown.length - 1) % shown.length : 0)
    else if ((event.key === 'Enter' || (event.key === ' ' && event.currentTarget === list.current)) && shown[active]) toggle(shown[active]!)
    else return
    event.preventDefault()
  }
  return (
    <>
      {searchable && (
        <SearchRow
          autoFocus
          role="combobox"
          aria-expanded
          aria-controls={id}
          aria-activedescendant={shown[active] ? `${id}-${active}` : undefined}
          aria-label="Search teams"
          placeholder="Search teams"
          value={search}
          onKeyDown={press}
          onChange={(event) => {
            setSearch(event.target.value)
            setAt(0)
          }}
        />
      )}
      <PickerList
        ref={list}
        id={id}
        tabIndex={searchable ? undefined : 0}
        onKeyDown={searchable ? undefined : press}
        aria-label={`Teams that can use ${name}`}
        aria-multiselectable
        aria-activedescendant={!searchable && shown[active] ? `${id}-${active}` : undefined}
        className="flex-1"
      >
        {shown.length === 0 && <p className="px-2 py-1.5 text-sm break-words text-muted-foreground">{search.trim() ? `No team matches “${search.trim()}”` : 'No teams in your organization.'}</p>}
        {shown.map((choice, index) => (
          <PickerRow
            key={choice.slug}
            id={`${id}-${index}`}
            label={choice.name}
            detail={choice.missing ? 'No longer in the list' : undefined}
            checked={picked.includes(choice.slug)}
            active={index === active}
            onPointerMove={() => index !== active && setAt(index)}
            onPointerDown={(event) => event.preventDefault()}
            onClick={() => toggle(choice)}
          />
        ))}
      </PickerList>
    </>
  )
}
