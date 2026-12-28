import { defineRest } from './api'
import { bool, list, obj, str } from './read'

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
})
