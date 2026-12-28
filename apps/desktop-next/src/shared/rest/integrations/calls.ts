import { defineRest } from '../api'
import { list, obj, seg, str, strings } from '../read'

const path = { slack: '/v1/slack/workspaces', linear: '/v1/bots/linear/installs' }
const authorize = { slack: { host: 'slack.com', page: '/oauth/v2/authorize' }, linear: { host: 'linear.app', page: '/oauth/authorize' } }
const grants = '/v1/policies/grants'
const same = (a: string[], b: string[]) => a.length === b.length && a.every((one) => b.includes(one))
const changed = () => new Error('Permissions changed. Refresh and check them again.')

function readGrants(value: unknown) {
  const answer = obj(value)
  if (!Array.isArray(answer.grants) || !answer.grantable) throw changed()
  const held = list(answer.grants).map((one) => ({ module: str(one.module), connector: str(one.connector), action: str(one.action) }))
  if (held.length !== answer.grants.length || held.some((one) => !one.module || !one.connector || !one.action)) throw changed()
  const available = Object.fromEntries(Object.entries(obj(answer.grantable)).map(([key, values]) => [key, strings(values)]))
  return { held, available }
}

export default defineRest<'integrations'>({
  'integrations.list': async ({ vendor }, rest) => {
    const data = obj(await rest.get(path[vendor]).catch(() => null))
    const rows = vendor === 'slack' ? data.workspaces : data.installs
    if (!Array.isArray(rows)) return null
    return list(rows).filter((row) => row.state !== 'revoked' && str(row.id)).map((row) => ({
      id: str(row.id), pending: row.state === 'pending',
      name: str(row.teamName) || str(row.workspaceName) || str(row.teamId) || str(row.workspaceId),
    }))
  },
  'integrations.start': async ({ vendor }, rest) => {
    const data = obj(await rest.post(vendor === 'slack' ? '/v1/slack/installs' : path.linear, {}))
    const url = URL.parse(str(data.authorizeUrl))
    const { host, page } = authorize[vendor]
    if (url?.protocol !== 'https:' || url.host !== host || url.pathname !== page || url.username) throw new Error('The install address is unavailable.')
    return url.href
  },
  'integrations.remove': async ({ vendor, id }, rest) => {
    if (obj(await rest.delete(`${path[vendor]}/${seg(id)}`)).removed !== true) throw new Error('Refresh to check this workspace.')
  },
  'integrations.grants': async (_, rest) => {
    try {
      const [rules, catalog] = await Promise.all([rest.get(grants), rest.get('/v1/modules')])
      const modules = list(catalog, 'modules').map(({ product, capability }) => ({ id: `${str(obj(product).slug)}/${str(obj(capability).slug)}`, name: str(obj(capability).name) || str(obj(capability).slug) })).filter(({ id }) => /^[\w-]+\/[\w-]+$/.test(id))
      return { modules, ...readGrants(rules) }
    } catch { return null }
  },
  'integrations.change': async ({ module, connector, actions, before }, rest) => {
    const { held, available } = readGrants(await rest.get(grants))
    const actual = held.filter((one) => one.module === module && one.connector === connector).map((one) => one.action)
    if (!same(actual, before) || !actions.every((one) => available[connector]?.includes(one))) throw changed()
    const result = obj(await rest.put(`${grants}/${module.split('/').map(seg).join('/')}`, { connector, actions }))
    if (result.module !== module || result.connector !== connector || !Array.isArray(result.actions) || !same(strings(result.actions), actions)) throw changed()
  },
})
