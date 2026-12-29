import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { ConnectorActions } from '@/features/connector-actions'
import { CardTitle, confirm, Loaded, Note, Row, SaveButton, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Button, Select, Sheet, Switch } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import type { Availability, ChatPolicy, Connection, Connector } from '@shared/rest/connections'
import { opensToAll, orderedTeams } from './connectorTeams'
import { canConnect, groupOf, GROUPS, inOrder, noWay } from './connectorWords'
import { Account, DRAWER, KeyForm, useConnect } from './ConnectorAccounts'
import { useConnectorFilters } from './ConnectorFilters'
import { backToTile, ConnectorShelf, ConnectorTile } from './ConnectorTile'
import { TeamPick } from './TeamPick'
import { ConnectorRequestsDecided, ConnectorRequestsOpen, showsOpenRequests, useConnectorRequests } from './ConnectorRequests'
import { RefreshConnectors, useAccounts, useCatalog } from './Connections'
import { AutomationGrants, WorkspaceInstalls } from './ConnectorInstalls'
import { WriteChoice } from './WriteChoice'

const LEVELS = [
  { value: 'disabled', label: 'Off' },
  { value: 'available', label: 'Personal accounts only' },
  { value: 'enabled_for_all', label: 'Everyone' },
]
const TABS = ['all', 'on', 'off', 'preview'] as const

/** What an answer means for the people here. */
function consequence(rule: Availability, org: string): string {
  const who = rule.teams.length > 0 ? 'Only these teams can use it' : ''
  const what =
    rule.availability === 'available'
      ? [who, 'Each person connects their own account, and agents use only that'].filter(Boolean).join('. ')
      : rule.availability === 'enabled_for_all'
        ? `${who || 'Everyone can use it'}. People without their own account use ${org}'s`
        : "Nobody can use it. Accounts stay connected but aren't used"
  return `${what}.${rule.byDefault ? ' This is the default.' : ''}`
}
/** "Everyone, only core and platform" */
const short = (availability: string, teams: string[]) => [LEVELS.find((l) => l.value === availability)?.label ?? availability, availability !== 'disabled' && teams.length > 0 && `only ${teams.join(', ')}`].filter(Boolean).join(', ')

/** What the organization allows. */
export function ConnectorRulesPage() {
  const access = useAccess()
  const rules = useQuery({ queryKey: ['connections', 'rules'], queryFn: () => call('connections.rules') })
  const catalog = useCatalog()
  const accounts = useAccounts()
  const filters = useConnectorFilters(TABS)
  const requests = useConnectorRequests()
  const above = showsOpenRequests(requests)
  const [open, setOpen] = useState<string>()
  return (
    <>
      <ConnectorRequestsOpen read={requests} />
      <Loaded query={rules} what="the organization's rules">
        {(data) => {
          const lines = inOrder(
            data.connectors.map((rule) => {
              // A rule for a connector that the catalog does not have: by its name.
              const known = catalog.data?.find((c) => c.id === rule.name)
              const connector: Connector = known ?? { id: rule.name, name: rule.name, purpose: '', category: '', oauth: false, offered: rule.offered, usable: 'unknown', connects: [], fields: [], about: '' }
              return { rule, known, connector, name: connector.name, accounts: (accounts.data ?? []).filter((a) => a.connector === rule.name && a.scope === 'org') }
            }),
          )
          const all = lines.map((line) => line.connector)
          const places = new Set(lines.map((line) => groupOf(line.rule)))
          const groups = GROUPS.map((group) => ({ ...group, list: lines.filter((line) => groupOf(line.rule) === group.id && filters.shows(line.connector, group.id, all, places)) })).filter((group) => group.list.length)
          const first = groups[0]?.list[0]
          const shown = lines.find((line) => line.rule.name === open)
          return (
            <>
              <section aria-label="Access" data-anchor="rules" className={above ? 'mt-8' : undefined}>
                {filters.bar(all, places, first && (() => setOpen(first.rule.name)), <RefreshConnectors busy={rules.isFetching} />, <CardTitle className="shrink-0">Access</CardTitle>)}
                {!groups.length && filters.nothing}
                {groups.map((group) => (
                  <ConnectorShelf key={group.id} title={group.title} hint={group.note}>
                    {group.list.map((line) => (
                      <Line key={line.rule.name} {...line} policy={data.chat} open={() => setOpen(line.rule.name)} />
                    ))}
                  </ConnectorShelf>
                ))}
              </section>
              <Changes policy={data.chat} />
              {shown && <Rule key={`${shown.rule.name}:${shown.rule.teams.join()}`} {...shown} policy={data.chat} close={() => (setOpen(undefined), backToTile(shown.rule.name))} />}
            </>
          )
        }}
      </Loaded>
      {access.can('chat_apps.manage') && (
        <>
          <WorkspaceInstalls vendor="slack" anchor="slack" />
          <WorkspaceInstalls vendor="linear" anchor="linear" />
        </>
      )}
      {access.can('policy.manage') && <AutomationGrants />}
      <ConnectorRequestsDecided read={requests} />
    </>
  )
}

function Changes({ policy }: { policy: ChatPolicy | null }) {
  return (
    <Section title="Write access">
      <Row label="Write access in sessions" hint={!policy ? "What is allowed didn't load whole, so it can't be changed here. Refresh to try again." : policy.enabled ? 'Nexus can make the changes you allow for each connector below.' : 'Nexus can only read. Bots and automations have their own permissions.'}>
        {policy && (
          <Switch
            label="Write access in sessions"
            checked={policy.enabled}
            onCheckedChange={(enabled) => confirm({ title: enabled ? 'Allow write access in sessions?' : 'Turn off write access in sessions?', action: enabled ? 'Allow' : 'Turn off', run: () => call('connections.setChatWrites', { base: policy, enabled }) })}
          />
        )}
      </Row>
    </Section>
  )
}

/** Asks with what is so now and what will be. The rule on the screen goes with it: another one by then is refused. */
function useChange(rule: Availability, name: string) {
  const access = useAccess()
  return (availability: string, teams: string[]) =>
    confirm({
      title: `Change access to ${name}?`,
      body: `Now: ${short(rule.availability, rule.teams)}. After: ${short(availability, teams)}. ${opensToAll(rule.teams, availability, teams) ? `This opens it to every team in ${access.orgName}. ` : ''}${consequence({ ...rule, availability, teams, byDefault: false }, access.orgName)}`,
      action: 'Change',
      run: () => call('connections.setRule', { base: rule, availability, teams }),
    })
}

function Level({ rule, name }: { rule: Availability; name: string }) {
  const change = useChange(rule, name)
  // Off keeps the teams: turned on again, it is not suddenly for everyone.
  return <Select label={`Access to ${name}`} value={rule.availability} options={LEVELS} onValueChange={(availability) => change(availability, rule.teams)} />
}

interface Facts {
  rule: Availability
  /** In the catalog. */
  known?: Connector
  connector: Connector
  /** The organization's own. */
  accounts: Connection[]
  policy: ChatPolicy | null
}

const allowed = ({ rule, policy }: Facts) => policy?.writes.filter((w) => w.connector === rule.name).length ?? 0

/** What is wrong with the organization's account, while somebody could use it. */
const troubleOf = ({ rule, accounts }: Facts) =>
  rule.availability === 'disabled' ? '' : accounts.some((a) => a.status === 'needs_reconnect') ? 'Reconnect needed' : accounts.some((a) => a.status === 'suspended') ? 'Suspended' : ''

/** One connector in the list. The rest about it opens from here. */
function Line({ open, ...facts }: Facts & { open(): void }) {
  const { rule, connector } = facts
  const count = allowed(facts)
  const trouble = troubleOf(facts)
  const level = LEVELS.find((l) => l.value === rule.availability)?.label ?? rule.availability
  const on = rule.availability !== 'disabled'
  // Off is what its group says already. The write permissions are kept there, so the tile still counts them.
  const says = [on && trouble && level, on && rule.teams.length > 0 && `Only ${rule.teams.join(', ')}`, count > 0 && `${count} write ${count === 1 ? 'permission' : 'permissions'}`]
  return (
    <div data-anchor={`rule-${rule.name}`} className="min-w-0 rounded-md">
      <ConnectorTile
        id={rule.name}
        name={connector.name}
        drawn={connector.drawn}
        purpose={connector.purpose}
        detail={says.filter(Boolean).join(' · ') || undefined}
        status={trouble ? { text: trouble, tone: 'warning' } : on ? { text: level, tone: 'neutral' } : null}
        open={open}
      />
    </div>
  )
}

/** One connector's rules, beside the list, which stays where it was. */
function Rule({ close, ...facts }: Facts & { close(): void }) {
  const { rule, known, connector, accounts, policy } = facts
  const access = useAccess()
  const allTeams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false })
  const [picked, setPicked] = useState(() => orderedTeams(rule.teams))
  const [choosing, setChoosing] = useState(false)
  const { name } = connector
  const saved = orderedTeams(rule.teams)
  const teams = allTeams.data
  // A team that was deleted is there by its id. It stays until someone removes it.
  const changed = picked.join() !== saved.join()
  const count = allowed(facts)
  const change = useChange(rule, name)
  const on = rule.availability !== 'disabled'
  // The server refuses a save that names a deleted team.
  const gone = teams && changed ? picked.filter((slug) => !teams.some((team) => team.slug === slug)) : []
  const teamsHint = allTeams.isError && !teams ? <span role="alert">Couldn&apos;t load the teams. Refresh to try again.</span> : !teams ? 'Loading teams…' : gone.length ? `No longer in the list: ${gone.join(', ')}. Remove ${gone.length === 1 ? 'it' : 'them'} to save.` : undefined
  return (
    <Sheet open onOpenChange={(open) => !open && close()} title={name} mark={<ServiceGlyph id={rule.name} name={name} drawn={connector.drawn} />} description={connector.purpose || undefined} className={DRAWER}>
      {rule.offered ? (
        <Section foot={consequence(rule, access.orgName)}>
          <Row label="Access">
            <Level rule={rule} name={name} />
          </Row>
          {on && (
            <Row label="Teams" hint={teamsHint}>
              <SaveButton aria-label={`Save the teams of ${name}`} disabled={!teams || gone.length > 0} changed={changed} onClick={() => change(rule.availability, picked)} />
              <TeamPick name={name} teams={teams ?? []} saved={rule.teams} picked={picked} onChange={setPicked} disabled={!teams} />
            </Row>
          )}
        </Section>
      ) : (
        // One this Gateway does not offer may only be turned off.
        <Section>
          <Row label="In preview, not available here yet" hint={`Current setting: ${short(rule.availability, rule.teams)}`}>
            <Button size="sm" disabled={!on} onClick={() => change('disabled', rule.teams)}>
              Turn off
            </Button>
          </Row>
        </Section>
      )}
      {/* What was allowed can be taken away from one that is off, too. */}
      {policy && ((on && rule.offered && known) || count > 0) && (
        <Section>
          <Row label="Write permissions" hint={count ? `${count} allowed` : 'None allowed'}>
            <Button size="sm" aria-label={`Edit write permissions of ${name}`} onClick={() => setChoosing(true)}>
              Edit
            </Button>
          </Row>
        </Section>
      )}
      {choosing && policy && <WriteChoice connector={connector} base={policy} add={on && rule.offered && !!known} close={() => setChoosing(false)} />}
      {known && ((rule.offered && known.connects.includes('org')) || accounts.length > 0) && <OrganizationAccounts connector={known} accounts={accounts} offered={rule.offered} />}
      {rule.offered && known && !known.connects.length && <Note>This connector uses your organization&apos;s setup, so there is no account to add here.</Note>}
      {known && (
        <Section title="Actions">
          <ConnectorActions connector={known.id} />
        </Section>
      )}
    </Sheet>
  )
}

function OrganizationAccounts({ connector, accounts, offered }: { connector: Connector; accounts: Connection[]; offered: boolean }) {
  const access = useAccess()
  const [form, setForm] = useState(false)
  const connect = useConnect(connector, 'org', () => setForm(!form))
  return (
    <Section title={`${access.orgName}'s account`} action={connect.status} foot={offered ? 'Used by people without their own account, when access is set to Everyone.' : undefined}>
      {accounts.map((account) => (
        <Account key={account.account} connector={connector} account={account} reconnect={offered && canConnect(connector) ? connect.press : undefined} />
      ))}
      {!accounts.length && (
        <Row label="Not connected" hint={canConnect(connector) ? undefined : noWay(connector.name)}>
          {canConnect(connector) && (
            <Button size="sm" disabled={connect.busy} aria-label={`${form && !connector.oauth ? 'Cancel connecting' : 'Connect'} ${access.orgName}'s ${connector.name} account`} aria-expanded={connector.oauth ? undefined : form} onClick={() => connect.press()}>
              {form && !connector.oauth ? 'Cancel' : 'Connect'}
            </Button>
          )}
        </Row>
      )}
      {form && !connector.oauth && canConnect(connector) && <KeyForm connector={connector} scope="org" done={() => setForm(false)} />}
    </Section>
  )
}
