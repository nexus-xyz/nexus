import type { FakeNexus } from '../nexus'
import type { World } from '../world'
import { ago, CLOUD, running, session, text, tool } from '../data'
import base from './default'

// Nexus with the least that it can do: it keeps one conversation, in memory only, and no watches. There are notes, rules and
// people it knows.

const day = (days: number) => ago(days * 1440)

export const nexus = {
  many: false,
  // It keeps no key of a question yet.
  unanswered: undefined,
  greeted: false,
  watches: undefined,
  routines: undefined,
  notes: [
    { id: 'n1', kind: 'people', text: 'Kim leads design. Ana leads finance.', createdAt: day(1), audience: 'dm', source: { kind: 'conversation', surface: 'slack' } },
    { id: 'n2', kind: 'preferences', text: 'Short answers, and no meetings before 10:00.', createdAt: day(3), audience: 'dm', source: { kind: 'added' } },
    { id: 'n3', kind: 'preferences', text: 'Aisle seat on trains.', createdAt: day(6), audience: 'dm', source: { kind: 'imported', from: 'chatgpt', import: 'imp_1' } },
    { id: 'n4', kind: 'routines', text: 'The weekly report goes out on Fridays.', createdAt: day(9), audience: 'channel', platform: 'slack', source: { kind: 'conversation', surface: 'slack' } },
    { id: 'n5', text: 'The build machine is called Otter.', createdAt: day(12), audience: 'dm', source: { kind: 'told', surface: 'api' }, editedAt: day(2) },
  ],
  learning: true,
  approvals: { tiers: 'on', own: null, rules: [{ id: `allow_${'a'.repeat(24)}`, kind: 'send', to: 'kim@acme.example', since: day(4) }, { id: `allow_${'b'.repeat(24)}`, kind: 'rsvp', since: day(8) }], trust: { u_kim: 'replies' } },
  links: [{ id: 'l1', agent: 'slack', label: 'Slack', createdAt: day(40) }, { id: 'l2', agent: 'telegram', label: 'Telegram', createdAt: day(12) }],
} satisfies Partial<FakeNexus>

/** What Nexus starts when it is asked to start a session. */
export const cloud = {
  ...base.cloud,
  sessions: [...base.cloud.sessions, session('cs_sync', 'Make the sync test stable', { project: 'pr_docs', where: CLOUD, minutes: 1 }, running('Make the sync test stable', text('The test waits for a fixed time. I look at what it waits for.'), tool('Bash', { command: 'npm test -- sync' })))],
}

export default { ...base, cloud, rest: { ...(base as World).rest, nexus } } satisfies World
