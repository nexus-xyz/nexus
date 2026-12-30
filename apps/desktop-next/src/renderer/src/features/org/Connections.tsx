import { useQuery, useQueryClient } from '@tanstack/react-query'
import { RefreshCw } from 'lucide-react'
import { useState } from 'react'
import { ConnectorActions } from '@/features/connector-actions'
import { Loaded, Note, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Badge, Button, EmptyState, IconButton, Sheet, Switch } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import type { Connection, Connector } from '@shared/rest/connections'
import { works } from '@shared/rest/connectorConsent'
import { canConnect, inOrder, noWay, shelfOf, SHELVES, statusOf, tabOf } from './connectorWords'
import { Account, DRAWER, KeyForm, useConnect } from './ConnectorAccounts'
import { asked, ConnectorAsk, useRequests } from './ConnectorAsk'
import { useConnectorFilters } from './ConnectorFilters'
import { backToTile, ConnectorShelf, ConnectorTile } from './ConnectorTile'
import { CustomMcp } from './CustomMcp'

const TABS = ['all', 'connected', 'discover', 'preview'] as const

export const useCatalog = () => useQuery({ queryKey: ['connections', 'catalog'], queryFn: () => call('connections.catalog') })
export const useAccounts = () => useQuery({ queryKey: ['connections', 'mine'], queryFn: () => call('connections.list'), refetchOnWindowFocus: 'always' })

/** Reads the connectors, their accounts and their rules again. */
export function RefreshConnectors({ busy }: { busy: boolean }) {
  const client = useQueryClient()
  return <IconButton icon={RefreshCw} label="Refresh" busy={busy} disabled={busy} onClick={() => void client.invalidateQueries({ queryKey: ['connections'] })} />
}

export function Connections() {
  const access = useAccess()
  const catalog = useCatalog()
  const accounts = useAccounts()
  const filters = useConnectorFilters(TABS)
  // Kept here, not in the row: a connector that gets an account moves to another shelf, and its drawer stays.
  const [open, setOpen] = useState<Opened | null>(null)
  const own = access.can('connections.manage_own')
  return (
    <>
      {(catalog.isRefetchError || accounts.isRefetchError) && <Note tone="warning">Couldn&apos;t refresh, so this list may be out of date. Try Refresh again.</Note>}
      <Loaded query={catalog} what="the connectors">
        {(all) => (
          <Loaded query={accounts} what="your accounts">
            {(listed) => {
              const mine = (id: string) => listed.filter((a) => a.connector === id && a.scope !== 'org')
              const shared = (id: string) => listed.filter((a) => a.connector === id && a.scope === 'org')
              const placed = inOrder(all.map((c) => ({ name: c.name, connector: c, accounts: listed.filter((a) => a.connector === c.id), shelf: shelfOf(c, mine(c.id), own, shared(c.id).length > 0) })).filter((one) => one.shelf))
              if (!placed.length) return [<EmptyState key="none" title="No connectors are available" description="Ask your administrator to make a connector available, then refresh this page." action={<RefreshConnectors busy={catalog.isFetching || accounts.isFetching} />} />, <CustomMcp key="custom-mcp" />]
              const seen = placed.map((one) => one.connector)
              const places = new Set(placed.map((one) => tabOf(one.shelf!)))
              const shelves = SHELVES.map((shelf) => ({ ...shelf, list: placed.filter((one) => one.shelf === shelf.id && filters.shows(one.connector, tabOf(shelf.id), seen, places)).map((one) => one.connector) })).filter((shelf) => shelf.list.length)
              const first = shelves[0]?.list[0]
              const shown = open && all.find((c) => c.id === open.id)
              return [
                <div key="filters">{filters.bar(seen, places, first && (() => setOpen({ id: first.id })), <RefreshConnectors busy={accounts.isFetching} />)}</div>,
                shown && <Details key="details" typing={open.form} connector={shown} accounts={mine(shown.id)} shared={shared(shown.id)} own={own} close={() => (setOpen(null), backToTile(shown.id))} />,
                !shelves.length && <div key="nothing">{filters.nothing}</div>,
                ...shelves.map((shelf) => (
                  <ConnectorShelf key={shelf.id} title={shelf.title} hint={shelf.note} anchor={shelf.id}>
                    {shelf.list.map((connector) => (
                      <One key={connector.id} connector={connector} accounts={mine(connector.id)} shared={shared(connector.id)} own={own} open={setOpen} />
                    ))}
                  </ConnectorShelf>
                )),
                <CustomMcp key="custom-mcp" />,
              ]
            }}
          </Loaded>
        )}
      </Loaded>
      <AgentWrites />
    </>
  )
}

type Opened = { id: string; form?: boolean }

/** Whether the person can add an account of their own. */
export const personalFor = (connector: Connector, own: boolean) => own && connector.connects.includes('user') && connector.offered && connector.usable === 'yes'

function One({ connector, accounts, shared, own, open }: { connector: Connector; accounts: Connection[]; shared: Connection[]; own: boolean; open(what: Opened): void }) {
  const access = useAccess()
  const status = statusOf(connector, accounts, own)
  const connect = useConnect(connector, 'user', () => open({ id: connector.id, form: true }))
  const asks = connector.offered && connector.usable === 'no' && !access.can('policy.manage')
  const who = accounts.map((a) => a.label).join(', ') || (shared.length ? `${shared.map((a) => a.label).join(', ')}, shared by ${access.orgName}` : '')
  return (
    <div data-anchor={connector.id} className="min-w-0 rounded-md">
      <ConnectorTile
        id={connector.id}
        name={connector.name}
        drawn={connector.drawn}
        purpose={connector.purpose}
        detail={who || undefined}
        status={status}
        open={() => open({ id: connector.id })}
        action={
          asks ? (
            <ConnectorAsk connector={connector} />
          ) : personalFor(connector, own) && canConnect(connector) && accounts.length === 0 ? (
            <>
              {connect.status}
              <Button size="sm" disabled={connect.busy} onClick={() => connect.press()}>
                {shared.length ? 'Connect your own' : 'Connect'}
              </Button>
            </>
          ) : undefined
        }
      />
    </div>
  )
}

/** One connector, beside the list, which stays where it was. Escape closes it and leaves Settings open. */
function Details({ typing = false, connector, accounts, shared, own, close }: { typing?: boolean; connector: Connector; accounts: Connection[]; shared: Connection[]; own: boolean; close(): void }) {
  const access = useAccess()
  const personal = personalFor(connector, own)
  const requests = useRequests()
  const asks = connector.offered && connector.usable === 'no' && !access.can('policy.manage')
  const held = asks ? requests.data?.find((one) => one.connector === connector.id && one.state === 'held') : undefined
  const [form, setForm] = useState(typing)
  const connect = useConnect(connector, 'user', () => setForm(!form))
  return (
    <Sheet open onOpenChange={(open) => !open && close()} title={connector.name} mark={<ServiceGlyph id={connector.id} name={connector.name} drawn={connector.drawn} />} description={connector.purpose || undefined} className={DRAWER}>
      {!connector.offered && <Note>{connector.name} is in preview and not available here yet. Your accounts are saved but not used.</Note>}
      {connector.offered && connector.usable === 'unknown' && <Note tone="warning">Couldn&apos;t check whether you can use {connector.name}. Close this panel and select Refresh in Connectors.</Note>}
      {held && <Note>{asked(held, access.orgName, access.teams)}</Note>}
      {((own && accounts.length > 0) || shared.length > 0 || personal) && (
        <Section title="Accounts" action={connect.status}>
          {own && accounts.map((account) => <Account key={account.account} connector={connector} account={account} shares={shared.length > 0} reconnect={personal && canConnect(connector) ? connect.press : undefined} />)}
          {shared.map((account) => (
            <Row key={account.account} label={account.label} hint={accounts.length ? `Shared by ${access.orgName}` : `Shared by ${access.orgName}. Agents use it if you don't connect your own.`}>
              {!works(account) && <Badge tone="warning">{account.status === 'suspended' ? 'Suspended' : 'Reconnect needed'}</Badge>}
            </Row>
          ))}
          {personal && (
            <Row label={accounts.length ? 'Another account' : 'Your own account'} hint={canConnect(connector) ? undefined : noWay(connector.name)}>
              {canConnect(connector) && (
                <Button size="sm" disabled={connect.busy} aria-expanded={connector.oauth ? undefined : form} onClick={() => connect.press()}>
                  {form && !connector.oauth ? 'Cancel' : accounts.length ? 'Add account' : 'Connect'}
                </Button>
              )}
            </Row>
          )}
          {form && personal && !connector.oauth && canConnect(connector) && <KeyForm connector={connector} scope="user" done={() => setForm(false)} />}
        </Section>
      )}
      <Section title="Actions">
        <ConnectorActions connector={connector.id} />
      </Section>
    </Sheet>
  )
}

function AgentWrites() {
  const queryKey = ['connections', 'agentWrites']
  const query = useQuery({ queryKey, queryFn: () => call('connections.agentWrites') })
  const save = useSave(queryKey)
  const label = 'Allow changes without asking in Nexus'
  return (
    <Section title="Write approvals" anchor="agent-writes" action={save.status}>
      <Loaded query={query} what="your write settings" rows={1}>
        {(policy) => policy ? (
          <Row label={label} hint={!policy.enabled ? 'Confirm each change in Nexus.' : policy.waiting
            ? 'Takes effect when your organization allows changes.'
            : 'Your agents can make changes your organization allows. An agent may still ask first.'}>
            <Switch label={label} checked={policy.enabled} disabled={save.busy}
              onCheckedChange={(enabled) => void save.save(() => call('connections.setAgentWrites', { enabled }))} />
          </Row>
        ) : <Row label="Agent write settings are unavailable" />}
      </Loaded>
    </Section>
  )
}
