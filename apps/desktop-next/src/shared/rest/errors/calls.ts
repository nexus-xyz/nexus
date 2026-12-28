import { deviceOf } from '../../device'
import { defineRest } from '../api'
import { once } from './once'

export default defineRest<'errors'>({
  'errors.send': async ({ errors, version, system }, rest) =>
    void (await rest.post('/v1/diagnostics/reports', {
      // Field by field: nothing else of an object goes out.
      reports: errors.map(({ kind, fatal, name, message, stack, occurredAt, version: its }) => ({ kind, fatal, name, message, stack, occurredAt, ...deviceOf(its ?? version, system) })),
    })),
  'errors.tell': async ({ errors }, rest) => void (await rest.post('/v1/diagnostics/errors', { errors })),
  'errors.active': async (activity, rest) => once(rest).tell('/v1/diagnostics/heartbeat', activity),
})
