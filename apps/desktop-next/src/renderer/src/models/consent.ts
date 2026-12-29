import type { QueryClient } from '@tanstack/react-query'
import { useAccount } from './account'
import type { Access } from './access'
import { dropAbout, failed, notify } from './notices'
import { call } from '@/services/platform'
import type { Connection } from '@shared/rest/connections'
import { type AccountScope, type Asked, returned } from '@shared/rest/connectorConsent'

// After a sign-in was opened in the browser, the accounts are read until the one asked for works. It goes on when the
// person leaves the page. It ends after five minutes, with the organization, with the right to connect, and when the
// person does something else with the connector's accounts.

const waiting = new Map<string, number>()
const EVERY = 3_000
const FOR = 5 * 60_000
const MINE = ['connections', 'mine']

const orgNow = () => {
  const { auth } = useAccount.getState()
  return auth.status === 'signed-in' ? auth.account.org : ''
}
const keyOf = (connector: string, scope: AccountScope) => `${connector}:${scope}`
/** One notice at a time for one connection. */
const aboutOf = (key: string) => `consent:${key}`
/** The next watch of this one. The one before it ends. */
const turnOf = (key: string) => {
  const turn = (waiting.get(key) ?? 0) + 1
  waiting.set(key, turn)
  return turn
}

export function stopConsent(connector: string, scope: AccountScope) {
  const key = keyOf(connector, scope)
  turnOf(key)
  dropAbout(aboutOf(key))
}

const may = (client: QueryClient, scope: AccountScope) => {
  const me = client.getQueryData<{ permissions: Parameters<Access['can']>[0][] }>(['me'])
  return !me || me.permissions.includes(scope === 'org' ? 'policy.manage' : 'connections.manage_own')
}

export interface Consent extends Omit<Asked, 'connector'> {
  connector: { id: string; name: string }
  /** Other connectors that the same approval brings. Any of them says that the person is back. */
  with?: readonly string[]
  /** The person sees that it is connected where they are, so no notice says it. */
  shown?(): boolean
}

/** Opens the browser for an account at the service, and looks for it to come back. `write`: one that may only read so far. */
export async function connect(client: QueryClient, connector: Consent['connector'], scope: AccountScope, { reconnect, write, shown }: Pick<Consent, 'shown'> & { reconnect?: string; write?: boolean } = {}) {
  // The accounts right before the browser opens: what comes back is held against them.
  const [{ url }, before] = await Promise.all([call('connections.oauth', { connector: connector.id, ...(scope === 'org' && { scope }), ...(write && { write }) }), write ? null : call('connections.verified').catch(() => null)])
  if (!url) throw new Error('Nexus sent no address to approve it at.')
  const about = aboutOf(keyOf(connector.id, scope))
  void call('app.openExternal', { url }).catch((error: unknown) => (dropAbout(about), failed("Couldn't open the browser")(error)))
  const approve = 'Approve it in your browser.'
  // The account worked before, so nothing here can tell when it is done.
  if (write) return notify(approve, { about })
  if (!before) return notify(approve, { about, description: "Then refresh this page: your accounts couldn't be checked just now." })
  notify(approve, { about })
  void watchConsent(client, { connector, scope, reconnect, before, shown })
}

export async function watchConsent(client: QueryClient, { connector, with: others = [], scope, reconnect, before, shown }: Consent) {
  const key = keyOf(connector.id, scope)
  const about = aboutOf(key)
  const org = orgNow()
  const turn = turnOf(key)
  const on = () => waiting.get(key) === turn && orgNow() === org && may(client, scope)
  /** Another organization, or no right to it any more. A later watch has a notice of its own. */
  const ended = () => void (waiting.get(key) === turn && dropAbout(about))
  const until = Date.now() + FOR
  while (Date.now() < until) {
    await new Promise((done) => setTimeout(done, EVERY))
    if (!on()) return ended()
    const now = await call('connections.verified').catch(() => undefined)
    if (!on()) return ended()
    const one = now && returned({ connector: connector.id, scope, reconnect, before }, now)
    const other = now && others.map((id) => returned({ connector: id, scope, before }, now)).find(Boolean)
    // An account of theirs that works again is as good as a new one here.
    const came = one ?? (other && { ...other, is: 'right' as const })
    if (!came) continue
    waiting.delete(key)
    // A list that was asked for before may answer after this one.
    await client.cancelQueries({ queryKey: MINE })
    client.setQueryData<Connection[]>(MINE, now)
    // They are saved one after the other, and this list may be from in between.
    if (others.length) setTimeout(() => void client.invalidateQueries({ queryKey: MINE }), EVERY)
    // GitHub gives the cloud its repositories, too.
    if (connector.id === 'github') void client.invalidateQueries({ queryKey: ['repositories'] })
    const { label } = came.account
    if (came.is === 'right' && shown?.()) dropAbout(about)
    else if (came.is === 'right') notify(`${connector.name} is connected as ${label}${scope === 'org' ? ', for the organization' : ''}.`, { tone: 'success', about })
    else if (reconnect === undefined) notify(`No new ${connector.name} account was added`, { stays: true, about, description: `You signed in as ${label}, which works again.` })
    else {
      const wanted = before.find((a) => a.connector === connector.id && a.account === reconnect)?.label
      notify(`That was another ${connector.name} account`, { stays: true, about, description: `You signed in as ${label}. ${wanted ?? 'The one you chose'} still needs to be reconnected.` })
    }
    return
  }
  waiting.delete(key)
  notify(`Couldn't confirm the ${connector.name} account`, { tone: 'error', about, description: 'If you approved it, refresh Connectors to check again.' })
}
