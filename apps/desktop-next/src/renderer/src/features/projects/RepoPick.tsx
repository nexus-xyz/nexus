import { type KeyboardEvent, useEffect, useId, useRef, useState } from 'react'
import { X } from 'lucide-react'
import type { LinkedRepo } from '@shared/rest/projects'
import { AgentMark, Icon, PickerList, PickerRow, SearchRow } from '@/ui'

/** "acme/" quiet, "web" not. */
function RepoName({ name }: { name: string }) {
  const at = name.indexOf('/') + 1
  return (
    <>
      <span className="text-muted-foreground">{name.slice(0, at)}</span>
      {name.slice(at)}
    </>
  )
}

const BOX = 'flex min-h-0 flex-col overflow-hidden rounded-md ring-1 ring-ring-control ring-inset'
/** As tall with no list as with one, so the window never changes its size. On a phone it takes what is left. */
export const REPO_BOX = `${BOX} h-[clamp(180px,calc(100vh-380px),344px)] max-sm:h-auto max-sm:min-h-[220px] max-sm:flex-1`

/** The repositories of a project: a search, the list, and under it those that are chosen. */
export function RepoPick({ repos, loading, picked, onToggle }: { repos: readonly LinkedRepo[]; loading: boolean; picked: readonly LinkedRepo[]; onToggle(repo: LinkedRepo): void }) {
  const id = useId()
  const [search, setSearch] = useState('')
  const [at, setAt] = useState(0)
  const list = useRef<HTMLDivElement>(null)
  const words = search.trim().toLowerCase().split(/\s+/)
  const found = repos.filter(({ name }) => words.every((word) => name.toLowerCase().includes(word)))
  const active = Math.min(at, found.length - 1)
  useEffect(() => void list.current?.querySelector('[data-active]')?.scrollIntoView({ block: 'nearest' }), [active])
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return
    if (event.key === 'ArrowDown') setAt(found.length ? (active + 1) % found.length : 0)
    else if (event.key === 'ArrowUp') setAt(found.length ? (active + found.length - 1) % found.length : 0)
    // With Mod it is the window's: create.
    else if (event.key === 'Enter' && !event.metaKey && !event.ctrlKey) found[active] && onToggle(found[active])
    else if (event.key === 'Escape' && search) setSearch('')
    else return
    event.preventDefault()
  }
  return (
    <div className={REPO_BOX}>
      <SearchRow
        autoFocus
        data-repo-search
        role="combobox"
        aria-expanded
        aria-controls={id}
        aria-activedescendant={found[active] ? `${id}-${active}` : undefined}
        aria-label="Search repositories"
        placeholder="Search repositories"
        value={search}
        onKeyDown={press}
        onChange={(event) => (setSearch(event.target.value), setAt(0))}
      />
      {loading ? (
        <div role="status" aria-label="Loading repositories" className="flex flex-1 flex-col gap-1 p-1.5">
          {['w-40', 'w-52', 'w-36', 'w-48', 'w-44'].map((width) => (
            <div key={width} className="flex h-9 items-center gap-2.5 px-2">
              <span className="size-4 rounded-full bg-muted" />
              <span className={`h-3 rounded-xs bg-muted ${width}`} />
            </div>
          ))}
        </div>
      ) : (
        <PickerList ref={list} id={id} aria-label="Repositories" aria-multiselectable className="flex-1">
          {found.length === 0 && <p className="px-2 py-1.5 text-sm break-words text-muted-foreground">No repository matches “{search.trim()}”</p>}
          {found.map((repo, index) => (
            <PickerRow
              key={repo.key}
              id={`${id}-${index}`}
              mark={<AgentMark of="github" size={16} />}
              label={<RepoName name={repo.name} />}
              title={repo.name}
              className="min-h-9"
              checked={picked.some(({ key }) => key === repo.key)}
              active={index === active}
              onPointerMove={() => index !== active && setAt(index)}
              // The keys stay with the search.
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => onToggle(repo)}
            />
          ))}
        </PickerList>
      )}
      {/* Under the list, so that no row moves under the pointer when the first one is chosen. */}
      {picked.length > 0 && (
        <ul aria-label="Chosen repositories" className="scroll-y flex max-h-[76px] shrink-0 flex-wrap gap-1.5 border-t border-border p-2">
          {picked.map((repo) => (
            <li key={repo.key} className="flex max-w-full">
              <button type="button" title={`Remove ${repo.name}`} aria-label={`Remove ${repo.name}`} className="focus-ring transition-state flex h-7 min-w-0 items-center gap-1.5 rounded-full bg-muted pr-2 pl-2.5 text-sm text-foreground hover:bg-hover" onClick={() => onToggle(repo)}>
                <AgentMark of="github" size={13} />
                <span className="truncate">
                  <RepoName name={repo.name} />
                </span>
                <Icon icon={X} size={13} className="shrink-0 text-icon" />
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
