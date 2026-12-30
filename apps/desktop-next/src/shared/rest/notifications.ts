import { GatewayError } from '../gateway'
import { defineRest } from './api'
import { bool, list, obj, seg, str } from './read'

export interface Channel {
  group: string
  channel: string
  on: boolean
  /** Required notices: always on. */
  locked: boolean
  available: boolean
}
export interface MonthReport {
  on: boolean
  applies: boolean
}

declare module './api' {
  interface RestApi {
    'notifications.settings': { params: void; result: Channel[] }
    'notifications.set': { params: { group: string; channel: string; on: boolean }; result: Channel[] }
    'notifications.monthReport': { params: void; result: MonthReport }
    'notifications.setMonthReport': { params: { on: boolean }; result: MonthReport }
    /** The public key a browser subscribes with. Null: this Nexus sends no push to browsers. */
    'notifications.pushKey': { params: void; result: string | null }
    /** `token`: the browser's subscription, as JSON. Answers the device's id. The same one again answers the same id. */
    'notifications.addBrowser': { params: { token: string }; result: string }
    'notifications.dropBrowser': { params: { id: string }; result: void }
  }
}

const channels = (answer: unknown): Channel[] =>
  list(obj(answer).settings).flatMap((one) => {
    const [group, channel] = [str(one.group), str(one.channel)]
    return group && channel ? [{ group, channel, on: one.setting === 'on', locked: bool(one.locked) || bool(one.required), available: one.available !== false }] : []
  })
const report = (answer: unknown): MonthReport => ({ on: bool(obj(answer).on), applies: bool(obj(answer).applies) })

export default defineRest<'notifications'>({
  'notifications.settings': async (_p, rest) => channels(await rest.get('/v1/notifications/settings')),
  'notifications.set': async ({ group, channel, on }, rest) => channels(await rest.put('/v1/notifications/settings', { settings: [{ group, channel, setting: on ? 'on' : 'off' }] })),
  'notifications.monthReport': async (_p, rest) => report(await rest.get('/v1/notifications/settings/month-report')),
  'notifications.setMonthReport': async ({ on }, rest) => report(await rest.put('/v1/notifications/settings/month-report', { on })),
  'notifications.pushKey': (_p, rest) =>
    rest.get('/v1/notifications/push-key').then(
      (answer) => str(obj(answer).publicKey) || null,
      (error: unknown) => {
        if (error instanceof GatewayError && (error.status === 404 || error.status === 503)) return null
        throw error
      },
    ),
  'notifications.addBrowser': async ({ token }, rest) => {
    const id = str(obj(await rest.post('/v1/notifications/devices', { platform: 'web', token })).id)
    if (!id) throw new Error('Nexus did not add this browser. Try again.')
    return id
  },
  'notifications.dropBrowser': async ({ id }, rest) => {
    try {
      await rest.delete(`/v1/notifications/devices/${seg(id)}`)
    } catch (error) {
      // Gone already.
      if (!(error instanceof GatewayError && error.status === 404)) throw error
    }
  },
})
