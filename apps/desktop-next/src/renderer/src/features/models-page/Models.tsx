import { useQuery } from '@tanstack/react-query'
import { type ReactNode, useState } from 'react'
import { folded } from '@/lib/folded'
import { older } from '@/lib/older'
import { matches } from '@shared/view-models'
import { Loaded, PageSearch, Section, Table } from '@/features/settings'
import { navigate, useNavigation } from '@/models/navigation'
import { call } from '@/services/platform'
import type { Model } from '@shared/rest/policy'
import { Badge, Button, Select } from '@/ui'
import { price, tokens, maker } from './format'
import { ModelUse } from './ModelUse'

export function Models() {
  const models = useQuery({ queryKey: ['models'], queryFn: () => call('policy.models') })
  const [query, setQuery] = useState('')
  const [picked, setPicked] = useState('all')
  const [everything, setEverything] = useState(false)
  const row = useNavigation((s) => (s.route.name === 'settings' ? (s.route.params as { row?: string }).row : undefined))
  const opened = models.data?.find((m) => m.id === row)
  if (opened) return <ModelUse model={opened} />
  return (
    <>
      <Loaded query={models} what="the catalog">
        {(all) => (
          <>
            <PageSearch
              label="Search models"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              trailing={<Select label="Provider" value={picked} onValueChange={setPicked} options={[{ value: 'all', label: 'All providers' }, ...[...new Set(all.map((m) => m.provider))].map((p) => ({ value: p, label: maker(p) }))]} />}
            />
            {(() => {
              const found = all.filter((m) => (picked === 'all' || m.provider === picked) && matches(query, [m.name, m.id, m.provider]))
              const later = found.filter((m) => m.comingSoon)
              const services = found.filter((m) => !m.comingSoon && m.service)
              const now = found.filter((m) => !m.comingSoon && !m.service)
              // A search looks at every model, so it folds none away.
              const old = query ? new Set<string>() : older(now.map((m) => ({ key: m.id, maker: m.provider, name: m.name })))
              return (
                <>
                  {(now.length > 0 || !found.length) && (
                    <ModelTable label="Models" hint="Prices per million tokens" rows={everything ? now : now.filter((m) => !old.has(m.id))} empty={all.length ? 'No model matches.' : 'No models loaded. Try again in a moment.'}>
                      {old.size > 0 && (
                        <div className="flex justify-center py-2">
                          <Button size="sm" variant="ghost" aria-expanded={everything} onClick={() => setEverything(!everything)}>
                            {everything ? 'Hide older models' : `Show ${old.size} older ${old.size === 1 ? 'model' : 'models'}`}
                          </Button>
                        </div>
                      )}
                    </ModelTable>
                  )}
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

/** On a narrow table the context size leaves first, so names and prices stay. */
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
                  <button type="button" className="truncate text-left underline-offset-2 hover:underline" title={m.name} onClick={() => navigate('settings', { section: 'models', row: m.id })}>
                    {m.name}
                  </button>
                  {!m.comingSoon && !m.allowed && <Badge tone="warning">Blocked by policy</Badge>}
                </div>
                <div className="selectable truncate text-xs text-faint">{m.id}</div>
                <span className="hidden text-xs text-muted-foreground @max-xl:block">{folded([['Context', tokens(m.context)]])}</span>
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
