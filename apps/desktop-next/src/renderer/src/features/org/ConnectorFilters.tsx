import { type ReactNode, useRef, useState } from 'react'
import { PageSearch } from '@/features/settings'
import { Button, EmptyState, Segmented, Select } from '@/ui'
import type { Connector } from '@shared/rest/connections'
import { categoriesOf, isFound, type Tab, TAB_NAMES } from './connectorWords'

const ANY = 'any'

/** The search, the status and the category over a list of connectors. The person's page and the organization's have it. */
export function useConnectorFilters(tabs: readonly Tab[]) {
  const [query, setQuery] = useState('')
  const [tab, setTab] = useState<Tab>('all')
  const [picked, setCategory] = useState('')
  const field = useRef<HTMLDivElement>(null)
  const clear = () => {
    setQuery('')
    setTab('all')
    setCategory('')
    field.current?.querySelector('input')?.focus()
  }
  /** `places`: the filter that each shown connector is under. `first` opens with Enter. */
  const bar = (shown: readonly Connector[], places: ReadonlySet<Tab>, first: (() => void) | undefined, trailing?: ReactNode, lead?: ReactNode) => {
    const categories = categoriesOf(shown)
    // Preview is there only when something is in it.
    const offered = tabs.filter((one) => one !== 'preview' || places.has(one))
    return (
      <div ref={field}>
        <PageSearch
          label="Search connectors"
          lead={lead}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== 'Enter' || e.nativeEvent.isComposing || !query.trim() || !first) return
            e.preventDefault()
            first()
          }}
          trailing={trailing}
        />
        <div className="-mt-2 mb-5 flex flex-wrap items-center justify-between gap-2">
          <Segmented<Tab> label="Show" value={offered.includes(tab) ? tab : 'all'} onValueChange={setTab} options={offered.map((value) => ({ value, label: TAB_NAMES[value] }))} />
          {categories.length > 1 && (
            <Select label="Category" value={categories.includes(picked) ? picked : ANY} onValueChange={(value) => setCategory(value === ANY ? '' : value)} options={[{ value: ANY, label: 'All categories' }, ...categories.map((value) => ({ value, label: value }))]} />
          )}
        </div>
      </div>
    )
  }
  /** Whether this one shows. A filter that has nothing left to choose does not hide the rest. */
  const shows = (connector: Connector, place: Tab, shown: readonly Connector[], places: ReadonlySet<Tab>) =>
    (tab === 'all' || tab === place || (tab === 'preview' && !places.has(tab))) && isFound(connector, query, categoriesOf(shown).includes(picked) ? picked : '')
  const nothing = (
    <EmptyState
      title="No matching connectors"
      description="Try another search or filter."
      action={
        <Button size="sm" onClick={clear}>
          Show all connectors
        </Button>
      }
    />
  )
  return { bar, shows, nothing }
}
