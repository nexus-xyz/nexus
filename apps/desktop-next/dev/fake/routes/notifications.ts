import { part, Refused, type Routes } from '../routes'

const GROUPS = ['usage_and_billing', 'requests_and_approvals', 'automations_and_integrations', 'account_and_security']
const make = () => GROUPS.flatMap((group) => ['email', 'push'].map((channel) => ({ group, channel, setting: channel === 'email' ? 'on' : 'off', required: group === 'account_and_security' && channel === 'email', available: true })))

export default {
  'GET /v1/notifications/settings': ({ world }) => ({ settings: part(world, 'channels', make) }),
  'PUT /v1/notifications/settings': ({ world, body }) => {
    const all = part(world, 'channels', make)
    for (const next of (body as { settings: { group: string; channel: string; setting: string }[] }).settings) {
      const found = all.find((one) => one.group === next.group && one.channel === next.channel)
      // This computer's own choices are not Gateway's: it has only the two channels.
      if (!found || (next.setting !== 'on' && next.setting !== 'off')) throw new Refused(400, 'invalid_request', 'No such notification setting.')
      found.setting = next.setting
    }
    return { settings: all }
  },
  'GET /v1/notifications/settings/month-report': ({ world }) => ({ ...part(world, 'month', () => ({ on: false })), applies: true }),
  'PUT /v1/notifications/settings/month-report': ({ world, body }) => ({ ...Object.assign(part(world, 'month', () => ({ on: false })), body as object), applies: true }),
  // Any point of the curve will do: no push service ever sees it.
  'GET /v1/notifications/push-key': () => ({ publicKey: 'BEl62iUYgUivxIkv69yViEuiBIa-Ib9-SkvMeAtA3LFgDzkrxZJjSgSnfckjBJuBkr3qBUYIHBQFLXYp5Nksh8U' }),
  'POST /v1/notifications/devices': ({ world, body }) => {
    const all = part(world, 'browsers', () => [] as { id: string; platform: string; token: string }[])
    const { platform, token } = body as { platform?: string; token?: string }
    if (platform !== 'web' || !token) throw new Refused(400, 'invalid_request', 'a device needs a platform and a token, and nothing else')
    let one = all.find((known) => known.token === token)
    if (!one) all.push((one = { id: `ndv_${all.length + 1}`, platform, token }))
    return { id: one.id, platform }
  },
  'DELETE /v1/notifications/devices/:id': ({ world, params }) => {
    const all = part(world, 'browsers', () => [] as { id: string; platform: string; token: string }[])
    const at = all.findIndex(({ id }) => id === params.id)
    if (at < 0) throw new Refused(404, 'not_found', 'No such device.')
    return { id: all.splice(at, 1)[0]!.id, platform: 'web' }
  },
} satisfies Routes
