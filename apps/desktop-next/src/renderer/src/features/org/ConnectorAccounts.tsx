import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, FormRow, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { connect, stopConsent } from '@/models/consent'
import { call } from '@/services/platform'
import { Badge, Button, Input } from '@/ui'
import type { Connection, Connector } from '@shared/rest/connections'
import { type AccountScope, works } from '@shared/rest/connectorConsent'
import { canConnect, disconnectAsk, noWay, ownerOf } from './connectorWords'

// What a person and an organization share of a connector: its accounts.

/** Connect by browser sign-in, or by opening the key form. `press(account)`: that one again. */
export function useConnect(connector: Connector, scope: AccountScope, toggleForm: () => void) {
  const save = useSave()
  const client = useQueryClient()
  const press = (reconnect?: string) => {
    if (!connector.oauth) return toggleForm()
    return void save.save(() => connect(client, connector, scope, { reconnect }))
  }
  return { press, status: save.status, busy: save.busy }
}

/** The drawer of a connector: a row in it holds a name and two buttons. */
export const DRAWER = 'w-[min(460px,calc(100vw-32px))]'

/** `shares`: the organization has an account for this connector too. */
export function Account({ connector, account, shares, reconnect }: { connector: Connector; account: Connection; shares?: boolean; reconnect?(account: string): void }) {
  const { orgName, personal: alone } = useAccess()
  const scope = account.scope === 'org' ? 'org' : 'user'
  return (
    // What is wrong stands under the name: beside two buttons there is no room for it.
    <Row
      label={account.label}
      hint={
        <>
          {ownerOf(account, orgName, alone)}
          {!works(account) && <span className="block text-warning">{account.status === 'suspended' ? 'Suspended' : 'Reconnect needed'}</span>}
        </>
      }
    >
      {works(account) && <Badge tone="success">Connected</Badge>}
      {account.status === 'needs_reconnect' && reconnect && (
        <Button size="sm" aria-label={`Reconnect ${account.label}`} onClick={() => reconnect(account.account)}>
          Reconnect
        </Button>
      )}
      <Button
        size="sm"
        aria-label={`Disconnect ${account.label}`}
        onClick={() =>
          confirm({
            ...disconnectAsk(connector.name, account, orgName, { alone, shares }),
            action: 'Disconnect',
            danger: true,
            run: () => {
              stopConsent(connector.id, scope)
              return call('connections.disconnect', { connector: connector.id, account: account.account, org: scope === 'org' })
            },
          })
        }
      >
        Disconnect
      </Button>
    </Row>
  )
}

interface AccountsOfProps {
  scope: AccountScope
  title: string
  /** For the name of the button: "your", "Acme's". */
  whose: string
  foot?: string
  connector: Connector
  accounts: Connection[]
  shares?: boolean
  /** One can be added or connected again. */
  open: boolean
}
/** The accounts of one owner, beside the organization's rules, and the way to connect the first. */
export function AccountsOf({ scope, title, whose, foot, connector, accounts, shares, open }: AccountsOfProps) {
  const [form, setForm] = useState(false)
  const connect = useConnect(connector, scope, () => setForm(!form))
  const cancels = form && !connector.oauth
  return (
    <Section title={title} action={connect.status} foot={foot}>
      {accounts.map((account) => (
        <Account key={account.account} connector={connector} account={account} shares={shares} reconnect={open && canConnect(connector) ? connect.press : undefined} />
      ))}
      {!accounts.length && (
        <Row label="Not connected" hint={canConnect(connector) ? undefined : noWay(connector.name)}>
          {canConnect(connector) && (
            <Button size="sm" disabled={connect.busy} aria-label={`${cancels ? 'Cancel connecting' : 'Connect'} ${whose} ${connector.name} account`} aria-expanded={connector.oauth ? undefined : form} onClick={() => connect.press()}>
              {cancels ? 'Cancel' : 'Connect'}
            </Button>
          )}
        </Row>
      )}
      {cancels && canConnect(connector) && <KeyForm connector={connector} scope={scope} done={() => setForm(false)} />}
    </Section>
  )
}

export function KeyForm({ connector, scope, done }: { connector: Connector; scope: AccountScope; done(): void }) {
  const save = useSave(['connections'])
  const [fields, setFields] = useState<Record<string, string>>({})
  const missing = connector.fields.find((f) => f.required && !fields[f.name]?.trim())
  return (
    <form
      className="pb-3"
      onSubmit={(e) => {
        e.preventDefault()
        if (missing) return
        stopConsent(connector.id, scope)
        const sent = Object.fromEntries(Object.entries(fields).filter(([, value]) => value.trim()))
        void save.save(() => call('connections.connect', { connector: connector.id, fields: sent, ...(scope === 'org' && { scope }) }), `Connected ${connector.name}.`).then((ok) => ok && done())
      }}
    >
      {connector.fields.map((f) => (
        <FormRow key={f.name} label={f.label} hint={f.description}>
          {(id) => <Input id={id} type={f.secret ? 'password' : 'text'} autoComplete="off" placeholder={f.example} value={fields[f.name] ?? ''} onChange={(e) => setFields({ ...fields, [f.name]: e.target.value })} />}
        </FormRow>
      ))}
      <div className="flex items-center gap-3">
        <Button type="submit" variant="primary" size="sm" disabled={!!missing} loading={save.busy}>
          Connect
        </Button>
        {save.status}
      </div>
    </form>
  )
}
