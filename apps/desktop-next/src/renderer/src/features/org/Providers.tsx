import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Loaded, Note, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Input, KeyEnd, Switch } from '@/ui'
import type { Provider } from '@shared/rest/providers'

export function Providers() {
  const access = useAccess()
  const providers = useQuery({ queryKey: ['providers'], queryFn: () => call('providers.list') })
  const change = access.can('provider_keys.manage')
  return (
    <>
      {!change && <Note>Only owners and admins can change this.</Note>}
      <Loaded query={providers} what="the providers">
        {({ providers: all, keysError, policyError }) => (
          <>
            {change && policyError && <Note tone="danger">You can&apos;t turn providers on or off right now, because the organization&apos;s policy didn&apos;t load ({policyError}).</Note>}
            {keysError && <Note tone="danger">Couldn&apos;t load your saved keys: {keysError}</Note>}
            {all.length > 0 && (
              <Section foot="Nexus uses your own key first. Without one, it uses the cheapest provider that has the model.">
                {all.map((provider) => (
                  <ProviderRow key={provider.id} provider={provider} change={change} policyKnown={!policyError} />
                ))}
              </Section>
            )}
            {all.length === 0 && <Note>No providers are available.</Note>}
          </>
        )}
      </Loaded>
    </>
  )
}

function ProviderRow({ provider, change, policyKnown }: { provider: Provider; change: boolean; policyKnown: boolean }) {
  const save = useSave(['providers'], ['policy'])
  const [key, setKey] = useState<string | null>(null)
  const { key: paid, keyLast4: last4 } = provider
  const stored = paid === 'own' || paid === 'rejected' || paid === 'disabled'
  const problem = paid === 'rejected' ? `${provider.name} rejected your key. Add a new one.` : paid === 'disabled' ? provider.keyNotice || `Your key is turned off. To use it again, run \`nexus keys enable ${provider.id}\`.` : ''
  const whose = paid === 'nexus' ? 'billed to Nexus credits' : paid === 'own' && !last4 ? 'billed to your key' : paid === 'none' ? 'no key added' : ''
  const state = [`${provider.models} ${provider.models === 1 ? 'model' : 'models'}`, provider.enabled === false ? 'turned off' : provider.active ? '' : 'not used yet', whose].filter(Boolean).join(' · ')
  return (
    <div data-anchor={provider.id}>
      <Row
        label={provider.name}
        hint={
          <>
            {state}
            {paid === 'own' && last4 && (
              <>
                {' · your key '}
                <KeyEnd last4={last4} /> pays
              </>
            )}
            {problem && <span className="block text-destructive">{problem}</span>}
          </>
        }
      >
        {save.status}
        {change && paid !== 'nexus' && key === null && (
          <>
            <Button size="sm" aria-label={`${stored ? 'Replace the' : 'Add a'} ${provider.name} key`} onClick={() => setKey('')}>
              {stored ? 'Replace key' : 'Add key'}
            </Button>
            {stored && (
              <Button size="sm" variant="ghost" aria-label={`Remove the ${provider.name} key`} onClick={() => confirm({ title: `Remove your ${provider.name} key?`, body: "Agents can't run on this provider without a key or a plan of their own.", action: 'Remove key', danger: true, run: () => call('providers.removeKey', { id: provider.id }) })}>
                Remove
              </Button>
            )}
          </>
        )}
        {provider.enabled !== undefined && (
          <Switch
            label={`${provider.name} is on`}
            checked={provider.enabled}
            disabled={!policyKnown || !change}
            onCheckedChange={(on) =>
              confirm({
                title: on ? `Turn ${provider.name} on?` : `Turn ${provider.name} off?`,
                body: on ? 'People can use its models again.' : 'Nobody in the organization can use it until you turn it on again.',
                action: on ? 'Turn on' : 'Turn off',
                danger: !on,
                run: () => call('providers.enable', { id: provider.id, on }).then(() => notify(on ? `${provider.name} is on.` : `${provider.name} is off. Calls no longer use it.`, { tone: 'success' })),
              })
            }
          />
        )}
      </Row>
      {key !== null && (
        <form
          className="flex flex-wrap gap-2 py-3"
          onSubmit={(e) => {
            e.preventDefault()
            const secret = key.trim()
            if (secret) void save.save(() => call('providers.setKey', { id: provider.id, key: secret, replace: paid === 'rejected' }), `Saved your ${provider.name} key ending ${secret.slice(-4)}.`).then((ok) => ok && setKey(null))
          }}
        >
          <Input autoFocus type="password" autoComplete="off" aria-label={`${provider.name} API key`} placeholder="Paste the API key" value={key} onChange={(e) => setKey(e.target.value)} className="min-w-52 flex-1" />
          <Button type="submit" variant="primary" disabled={!key.trim()} loading={save.busy}>
            Save key
          </Button>
          <Button variant="ghost" onClick={() => setKey(null)}>
            Cancel
          </Button>
        </form>
      )}
    </div>
  )
}
