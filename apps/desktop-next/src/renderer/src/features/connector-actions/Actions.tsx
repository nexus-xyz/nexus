import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { matches } from '@shared/view-models/find'
import { Waiting } from '@/features/settings'
import { visible } from '@/lib/visible'
import { call } from '@/services/platform'
import { Button, Chevron, Collapse, SearchField } from '@/ui'
import { type Action, actionsOf, briefOf, grouped } from './words'

/** So many of a group show at first, when it has a few more than that. */
const FIRST = 8
const SEARCH_FROM = 13

export const useAbilities = (connector: string) => useQuery({ queryKey: ['connections', 'abilities', connector], queryFn: () => call('connections.abilities', { connector }) })

/** What Nexus can do with a connector, as the organization allows it now. */
export function ConnectorActions({ connector, off }: { connector: string; off?: boolean }) {
  const abilities = useAbilities(connector)
  const rules = useQuery({ queryKey: ['connections', 'rules'], queryFn: () => call('connections.rules') })
  if (abilities.isError) return <Failed why={abilities.error.message} again={() => void abilities.refetch()} />
  if (!abilities.data || rules.isPending) return <Waiting what="the actions" rows={2} />
  const chat = rules.data?.chat ?? null
  const actions = actionsOf(connector, abilities.data, chat)
  if (off) return <Actions key={connector} actions={actions.map((one) => ({ ...one, group: 'off' }))} />
  return <Actions key={connector} actions={actions} note={!chat && actions.some((one) => one.group === 'asks') ? "Couldn't check which changes are allowed. Some of these may be off." : undefined} />
}

export const Failed = ({ why, again }: { why: string; again(): void }) => (
  <div className="flex items-center gap-3 py-3 text-sm">
    <p className="min-w-0 flex-1 break-words text-destructive">Couldn&apos;t load the actions: {why}</p>
    <Button size="sm" onClick={again}>
      Try again
    </Button>
  </div>
)

/** A list of actions, by whether they ask. One line each; a press tells more. */
export function Actions({ actions, note }: { actions: readonly Action[]; note?: string }) {
  const [query, setQuery] = useState('')
  const [whole, setWhole] = useState<Record<string, boolean>>({})
  if (!actions.length) return <p className="py-3 text-sm text-muted-foreground">No actions</p>
  const groups = grouped(actions)
    .map((group) => ({ ...group, found: group.list.filter((one) => matches(query, [one.name, one.id ?? '', one.full])) }))
    .filter(({ found }) => found.length)
  return (
    <div className="flex flex-col gap-4 py-3">
      {actions.length >= SEARCH_FROM && <SearchField aria-label="Search actions" placeholder="Search actions" value={query} onChange={(e) => setQuery(e.target.value)} />}
      {note && <p className="text-hint text-warning">{note}</p>}
      {groups.map(({ id, title, list, found }) => {
        const all = !!query.trim() || whole[id] || list.length <= FIRST + 2
        return (
          <section key={id} aria-label={title}>
            <h4 className="flex items-baseline gap-2 text-sm font-medium text-foreground">
              {title}
              <span className="font-normal text-faint tabular-nums">{found.length}</span>
            </h4>
            <ul className="mt-1">
              {(all ? found : found.slice(0, FIRST)).map((one) => (
                <One key={one.key} action={one} />
              ))}
            </ul>
            {!all && (
              <Button variant="ghost" size="sm" className="mt-0.5 -ml-2.5 text-muted-foreground hover:text-foreground" onClick={() => setWhole({ ...whole, [id]: true })}>
                Show all {list.length}
              </Button>
            )}
          </section>
        )
      })}
      {!groups.length && <p className="text-sm text-muted-foreground">Nothing matches</p>}
    </div>
  )
}

function One({ action }: { action: Action }) {
  const [open, setOpen] = useState(false)
  const [full, setFull] = useState(false)
  const short = briefOf(action.full)
  return (
    <li>
      <button
        type="button"
        aria-expanded={open}
        className="focus-ring transition-state group/action -mx-2 flex min-h-8 w-[calc(100%+16px)] items-center gap-2 rounded-sm px-2 text-left text-sm text-secondary hover:bg-hover hover:text-foreground aria-expanded:text-foreground"
        onClick={() => setOpen(!open)}
      >
        <span className="min-w-0 flex-1 truncate">{action.name}</span>
        {action.unsure && <span className="shrink-0 text-xs text-warning">May change things</span>}
        <Chevron open={open} className="shrink-0 text-faint" />
      </button>
      <Collapse open={open} className="pt-0.5 pb-3">
        {action.unsure && <p className="text-hint text-pretty text-muted-foreground">The service doesn&apos;t say if this only reads, so it counts as a change.</p>}
        {!full && short && <p className="text-hint text-pretty break-words text-muted-foreground">{short}</p>}
        <button type="button" aria-expanded={full} className="focus-ring mt-1 rounded-sm text-xs text-faint hover:text-foreground" onClick={() => setFull(!full)}>
          {full ? 'Hide full description' : 'Full description'}
        </button>
        {full && (
          <div className="selectable mt-1.5 rounded-sm bg-well px-3 py-2 text-xs break-words whitespace-pre-wrap text-muted-foreground">
            {visible(action.full)}
            {action.id && <p className="mt-1.5 font-hint break-all text-faint">{visible(action.id)}</p>}
          </div>
        )}
      </Collapse>
    </li>
  )
}
