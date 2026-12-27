import type { World } from '../world'
import day from './default'

// The ordinary day, with a notice from Nexus to this build.

export default {
  ...day,
  rest: { notices: [{ id: 'ntc_1', severity: 'warning', title: 'Cloud sessions are slow today', message: 'Starting a cloud machine takes a few minutes longer than usual.', url: 'https://status.nexus.inc' }] },
} satisfies World
