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
} satisfies Routes
