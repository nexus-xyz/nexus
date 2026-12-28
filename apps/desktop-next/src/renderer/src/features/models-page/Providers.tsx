import { useQuery } from '@tanstack/react-query'
import { folded } from '@/lib/folded'
import { Loaded, Section, Table } from '@/features/settings'
import { call } from '@/services/platform'
import { Badge } from '@/ui'
import type { Model } from '@shared/rest/policy'
import type { Serving } from '@shared/rest/providers'
import { price, tokens } from './format'
import { ABOUT, charges, inOrder, STATE } from './serving'

/** Who serves each model, and what they charge beside its input and output price. */
export function Providers() {
  const serving = useQuery({ queryKey: ['providers', 'serving'], queryFn: () => call('providers.serving') })
  const models = useQuery({ queryKey: ['models'], queryFn: () => call('policy.models') })
  return (
    <Loaded query={serving} what="the providers">
      {(all) => (
        <Loaded query={models} what="the models">
          {(models) => inOrder(all).map((one) => <Provider key={one.id} provider={one} models={models.filter((model) => model.provider === one.id && !model.comingSoon)} />)}
        </Loaded>
      )}
    </Loaded>
  )
}

function Provider({ provider, models }: { provider: Serving; models: Model[] }) {
  const { about, site } = ABOUT[provider.id] ?? {}
  return (
    <Section
      title={provider.name}
      anchor={provider.id}
      hint={
        <>
          {about}
          {site && (
            <>
              {' '}
              <a className="underline-offset-2 hover:underline" href={site} target="_blank" rel="noreferrer">
                {site.replace(/^https:\/\/(www\.)?/, '')}
              </a>
            </>
          )}
        </>
      }
      action={<Badge tone={provider.state === 'active' ? 'success' : undefined}>{STATE[provider.state]}</Badge>}
      foot={[models.length > 0 && 'Prices per million tokens.', provider.host && `Calls go to ${provider.host}.`].filter(Boolean).join(' ')}
    >
      <dl className="flex flex-wrap gap-x-6 gap-y-3 py-3.5">
        {charges(provider).map(([label, value, note]) => (
          <div key={label} className="min-w-36 flex-1">
            <dt className="text-hint text-muted-foreground">{label}</dt>
            <dd className="text-base font-medium text-foreground tabular-nums">{value}</dd>
            <dd className="text-hint text-faint">{note}</dd>
          </div>
        ))}
      </dl>
      <Table
        label={`Models from ${provider.name}`}
        rows={models}
        rowKey={(m) => m.id}
        empty={provider.state === 'later' ? "Nexus doesn't use this provider yet." : 'No models listed.'}
        columns={[
          {
            head: 'Model',
            grow: true,
            cell: (m) => (
              <>
                <span title={m.id}>{m.name}</span>
                <span className="hidden text-xs text-muted-foreground @max-xl:block">{folded([['Context', tokens(m.context)], ['Longest answer', tokens(m.maxOutput)]])}</span>
              </>
            ),
          },
          { head: 'Context', end: true, wide: true, cell: (m) => tokens(m.context) },
          { head: 'Longest answer', end: true, wide: true, cell: (m) => tokens(m.maxOutput) },
          { head: 'In', end: true, cell: (m) => price(m.inputUsd) },
          { head: 'Out', end: true, cell: (m) => price(m.outputUsd) },
        ]}
      />
    </Section>
  )
}
