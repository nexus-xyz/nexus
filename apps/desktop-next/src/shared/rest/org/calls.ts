import { newIdempotencyKey } from '../../nexus-kit/idempotency-key'
import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { policyOf } from '../incognito'
import { bool, list, num, obj, seg, str, strings } from '../read'

/** `personalLocks`, as the Nexus app reads them: one without a name locks nothing. */
export function lockOf(settings: unknown, setting: string): { by: string; on?: boolean } | undefined {
  const locks = obj(settings).personalLocks
  for (const lock of Array.isArray(locks) ? locks.map(obj) : []) {
    const by = str(obj(lock.lockedBy).name).trim()
    if (lock.setting === setting && by) return { by, ...(typeof lock.value === 'boolean' && { on: lock.value }) }
  }
  return undefined
}

export default defineRest<'org'>({
  'org.managers': async (_, rest) => {
    const data = obj(await rest.get('/v1/billing/managers').catch(() => null))
    return Array.isArray(data.managers) ? list(data.managers).map((one) => str(one.userId)) : null
  },
  'org.manager': async ({ user, allow }, rest) => {
    const path = `/v1/billing/managers/${seg(user)}`
    if (allow) await rest.put(path)
    else await rest.delete(path)
  },
  'org.identity': async (change, rest) => {
    let result
    if ('data' in change) {
      const path = '/v1/orgs/logo'
      const body = Uint8Array.from(atob(change.data), (c) => c.charCodeAt(0))
      if (body.length > 1024 * 1024 || !['image/png', 'image/jpeg', 'image/webp'].includes(change.type)) throw new Error('Choose a PNG, JPEG or WebP up to 1 MB.')
      const response = await fetch(`${rest.base}${path}`, {
        method: 'POST', headers: { ...rest.headers('POST', path), 'content-type': change.type, 'idempotency-key': newIdempotencyKey() },
        body, redirect: 'error', signal: AbortSignal.timeout(30_000),
      })
      if (!response.ok) throw new Error('Logo upload is unavailable.')
      result = obj(await response.json())
    } else result = obj(await rest.patch('/v1/orgs/profile', change))
    if (!str(result.name)) throw new Error('Refresh to check the organization.')
    return { name: str(result.name), logo: str(result.imageUrl) }
  },
  'org.settings': async (_p, rest) => {
    const a = obj(await rest.shared('/v1/orgs/settings'))
    const expiry = obj(a['artifacts.external.expiry'])
    const flag = (key: string, usual: boolean) => (typeof a[key] === 'boolean' ? bool(a[key]) : usual)
    const historyLock = lockOf(a, 'localSessions')
    const errorLock = lockOf(a, 'crashReports')
    const memoryLock = lockOf(a, 'personalMemory')
    return {
      memberChoices: Object.fromEntries(list(a.personalLocks).map((one) => [str(one.setting), lockOf(a, str(one.setting))])),
      ...(historyLock && { historyLock }),
      ...(errorLock && { errorLock }),
      ...(memoryLock && { memoryLock }),
      retentionDays: num(a.chatRetentionDays) ?? null,
      defaultRetentionDays: num(obj(a.defaults).chatRetentionDays) ?? null,
      agentSubscriptions: bool(a.agentSubscriptions),
      requireDeviceApprovals: typeof a.requireDeviceApprovals === 'boolean' ? a.requireDeviceApprovals : null,
      searchEngine: str(a['webSearch.engine']) || null,
      searchModel: 'webSearch.model' in a ? str(a['webSearch.model']) || 'default' : undefined,
      searchHeldBack: bool(a['webSearch.requireZdr']) || ['allow', 'deny'].some((key) => strings(obj(a['webSearch.domains'])[key]).length > 0),
      sleep: typeof a.cloudIdleMinutes === 'number' ? { minutes: a.cloudIdleMinutes, usual: num(obj(a.defaults).cloudIdleMinutes) ?? 5 } : null,
      network: a.cloudEgress === undefined ? null : { set: a.cloudEgress === null ? null : { mode: obj(a.cloudEgress).mode === 'allow' ? 'allow' : 'open', hosts: strings(obj(a.cloudEgress).hosts) } },
      ...(Array.isArray(a.hiddenMobilePlaces) && { mobileHidden: strings(a.hiddenMobilePlaces) }),
      ...(policyOf(a) && { incognito: policyOf(a)! }),
      synced: str(a.sessionContent)
        ? {
            content: str(a.sessionContent),
            ...(typeof a.multiplayerSessions === 'boolean' && { watching: a.multiplayerSessions }),
            ...(typeof a.webSessionViewer === 'boolean' && { browser: a.webSessionViewer }),
            ...(typeof a.cloudHistory === 'boolean' && { cloudHistory: a.cloudHistory }),
          }
        : null,
      sharing:
        'artifacts.external' in a
          ? {
              external: str(a['artifacts.external']) || 'public',
              who: str(a['artifacts.external.who']) || 'everyone',
              code: flag('artifacts.external.code', false),
              continue: flag('artifacts.external.continue', true),
              pagesSupported: 'artifacts.pages' in a,
              pages: flag('artifacts.pages', true),
              pagesPublic: flag('artifacts.pages.public', false),
              pagesQueries: flag('artifacts.pages.queries', false),
              maxDays: num(expiry.maxDays) ?? null,
              required: bool(expiry.required),
              allow: strings(obj(a['artifacts.external.domains']).allow),
              deny: strings(obj(a['artifacts.external.domains']).deny),
            }
          : null,
    }
  },
  'org.setSetting': async ({ name, value }, rest) => void (await rest.put('/v1/orgs/settings', { [name]: value })),
  'org.placement': async (_p, rest) => {
    try {
      const [placement, providers] = await Promise.all([rest.get('/v1/cloud/placement'), rest.get('/v1/cloud/providers')])
      const a = obj(placement)
      return {
        where: a.placement === 'own_only' || a.placement === 'nexus_only' ? a.placement : 'nexus_and_own',
        starts: str(a.defaultProvider) || 'nexus',
        providers: list(providers, 'providers').map((one) => ({ id: str(one.id), name: str(one.name) || str(one.id) })),
      }
    } catch (error) {
      if (error instanceof GatewayError && (error.status === 403 || error.status === 404)) return null
      throw error
    }
  },
  'org.setPlacement': async (change, rest) => void (await rest.put('/v1/cloud/placement', change)),
  'org.reviewLevel': async (_p, rest) => {
    const a = obj(await rest.get('/v1/policies/review-events'))
    return { level: str(a.level), usual: bool(a.default) }
  },
  'org.setReviewLevel': async ({ level }, rest) => void (await rest.put('/v1/policies/review-events', { level })),
  'org.repositories': async (_p, rest) => {
    const [app, repos] = await Promise.all([rest.get('/v1/github/app'), rest.shared('/v1/github/repositories')])
    return {
      configured: bool(obj(app).configured),
      installUrl: str(obj(app).installUrl),
      repositories: list(repos, 'repositories', 'installations').map((r) => ({ fullName: str(r.fullName), branch: str(r.defaultBranch), private: bool(r.private), account: str(r.account), url: str(r.url), linkedAt: str(r.linkedAt) })),
    }
  },
  'org.installGithub': async (_p, rest) => {
    try {
      const start = obj(await rest.post('/v1/github/installations/start', { return: 'app' }))
      return { url: str(start.installUrl), connects: bool(start.connectsAccount) }
    } catch (error) {
      // A Gateway from before this path (24 Dec 2026): its link only brings the repositories.
      if (!(error instanceof GatewayError) || (error.status !== 404 && error.status !== 405)) throw error
      return { url: str(obj(await rest.get('/v1/github/app')).installUrl), connects: false }
    }
  },
  'org.designSystems': async (_p, rest) =>
    list(await rest.get('/v1/design-systems'), 'designSystems', 'data').map((d) => ({
      id: str(d.id),
      name: str(d.name),
      isDefault: bool(d.default) || bool(d.isDefault),
      builtIn: bool(d.builtIn),
      tokens: num(d.variableCount) ?? num(d.tokenCount) ?? 0,
      components: num(d.componentCount) ?? 0,
    })),
  'org.designSystem': async ({ id }, rest) => {
    const d = obj(await rest.get(`/v1/design-systems/${seg(id)}`))
    return {
      variables: list(d.variables).map((v) => ({ name: str(v.name), value: str(v.value), selector: str(v.selector) || ':root', kind: v.kind === 'color' || v.kind === 'length' || v.kind === 'font' ? v.kind : 'other' })),
      notes: str(d.notes),
      components: strings(d.components),
    }
  },
  'org.makeDefaultDesignSystem': async ({ id }, rest) => void (await rest.post(`/v1/design-systems/${seg(id)}/default`, {})),
})
