import { CLOUD, session, text, turn } from '../data'
import type { World } from '../world'
import channels from './channels'

// What a link to one message leads to: a long session of the cloud, where two answers say the same.

const place = (n: number) => `Stop ${n}: a small station, with a bakery on the square and a slow train every hour.`

export default {
  ...channels,
  cloud: {
    ...channels.cloud,
    sessions: [session('ch_route', 'Plan the route', { kind: 'chat', where: CLOUD, minutes: 20 }, Array.from({ length: 30 }, (_, i) => turn(`What is at stop ${i + 1}?`, text(i === 4 || i === 20 ? 'Nothing to see there. Skip it.' : place(i + 1)))).flat())],
  },
} satisfies World
