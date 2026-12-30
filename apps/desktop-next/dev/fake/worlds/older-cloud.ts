import { CLOUD, session, text, turn } from '../data'
import { start, type World } from '../world'

// Long cloud sessions with no project: Gateway searches what is said in them.

const place = (i: number) => turn(`Is place ${i} free in May?`, text(`Place ${i} has room for ${10 + (i % 30)} people.\n\n${'- It is near the station\n'.repeat(1 + (i % 9))}\nThe price for place ${i} is ${900 + i} euros.`))

export default {
  cloud: {
    orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }],
    start: start([]),
    sessions: [
      session('cs_places', 'Plan the offsite', { where: CLOUD, minutes: 30 }, Array.from({ length: 300 }, (_, i) => place(i + 1)).flat()),
      session('cs_hello', 'A short one', { where: CLOUD, minutes: 5 }, turn('Hello', text('Hi there.'))),
    ],
  },
} satisfies World
