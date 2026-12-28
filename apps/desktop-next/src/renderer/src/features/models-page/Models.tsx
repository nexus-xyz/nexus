import { useQuery } from '@tanstack/react-query'
import { type ReactNode, useState } from 'react'
import { older } from '@/lib/older'
import { matches } from '@shared/view-models'
import { Loaded, PageSearch, Section, Table } from '@/features/settings'
import { call } from '@/services/platform'
import type { Model } from '@shared/rest/policy'
import { Badge, Button, Select } from '@/ui'
import { price, tokens } from './format'

export function Models() {
  const models = useQuery({ queryKey: ['models'], queryFn: () => call('policy.models') })
  const [query, setQuery] = useState('')
  const [maker, setMaker] = useState('all')
  const [everything, setEverything] = useState(false)
  return (
    <>
      <Loaded query={models} what="the catalog">
        {(all) => (
          <>
            <PageSearch
              label="Search models"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              trailing={<Select label="Provider" value={maker} onValueChange={setMaker} options={[{ value: 'all', label: 'All providers' }, ...[...new Set(all.map((m) => m.provider))].map((p) => ({ value: p, label: p }))]} />}
            />
            {(() => {
              const found = all.filter((m) => (maker === 'all' || m.provider === maker) && matches(query, [m.name, m.id, m.provider]))
              const later = found.filter((m) => m.comingSoon)
              const services = found.filter((m) => !m.comingSoon && m.service)
              const now = found.filter((m) => !m.comingSoon && !m.service)
              // A search looks at every model, so it folds none away.
              const old = query ? new Set<string>() : older(now.map((m) => ({ key: m.id, maker: m.provider, name: m.name })))
              return (
                <>
                  <ModelTable label="Models" hint="Prices per million tokens" rows={everything ? now : now.filter((m) => !old.has(m.id))} empty={all.length ? 'No model matches.' : 'No models loaded. Try again in a moment.'}>
                    {old.size > 0 && (
                      <div className="flex justify-center py-2">
                        <Button size="sm" variant="ghost" aria-expanded={everything} onClick={() => setEverything(!everything)}>
                          {everything ? 'Hide older models' : `Show ${old.size} older ${old.size === 1 ? 'model' : 'models'}`}
                        </Button>
                      </div>
                    )}
                  </ModelTable>
                  {services.length > 0 && <ModelTable label="Services" hint="Used for tasks such as transcription. You can't pick these for a session." rows={services} />}
                  {later.length > 0 && <ModelTable label="Coming soon" rows={later} />}
                </>
              )
            })()}
          </>
        )}
      </Loaded>
    </>
  )
}

/** On a narrow window the context size leaves first, so names and prices stay. */
function ModelTable({ label, hint, rows, empty = '', children }: { label: string; hint?: string; rows: Model[]; empty?: string; children?: ReactNode }) {
  return (
    <Section title={label} hint={hint}>
      <Table
        label={label}
        rows={rows}
        rowKey={(m) => m.id}
        empty={empty}
        columns={[
          {
            head: 'Model',
            grow: true,
            cell: (m) => (
              <>
                <div className="flex items-center gap-2">
                  <span className="truncate" title={m.name}>{m.name}</span>
                  {!m.comingSoon && !m.allowed && <Badge tone="warning">Blocked by policy</Badge>}
                </div>
                <div className="selectable truncate text-xs text-faint">{m.id}</div>
              </>
            ),
          },
          { head: 'Context', end: true, wide: true, cell: (m) => tokens(m.context) },
          { head: 'In', end: true, cell: (m) => price(m.inputUsd) },
          { head: 'Out', end: true, cell: (m) => price(m.outputUsd) },
        ]}
      />
      {children}
    </Section>
  )
}
