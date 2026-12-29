import type { Connection } from '@shared/rest/connections'
import type { RestApi } from '@shared/rest/api'

type App = RestApi['org.repositories']['result']

/** What GitHub still needs. The Nexus app on GitHub gives Nexus the repositories; the person's own account is who a session
 *  in the cloud works as. `admin`: an owner or admin of the organization picks the repositories, and nobody else can. */
export type Need = 'repositories' | 'account' | 'nothing' | 'admin' | 'not-set-up'

export const ownAccount = (all: readonly Connection[] | undefined) => all?.find((one) => one.connector === 'github' && one.scope !== 'org' && one.status === 'active')

export function needOf({ configured, installUrl, repositories }: App, own: Connection | undefined, admin: boolean): Need {
  if (!configured) return 'not-set-up'
  if (admin && !repositories.length && installUrl) return 'repositories'
  if (!own) return 'account'
  return repositories.length ? 'nothing' : 'admin'
}

/** "acme and sam-dev" */
export const accountsOf = ({ repositories }: App) => [...new Set(repositories.map(({ account }) => account).filter(Boolean))].join(', ')
export const countOf = (count: number) => (count === 1 ? '1 repository' : `${count} repositories`)
