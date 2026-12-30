import type { FakeNexus } from '../nexus'
import type { World } from '../world'
import { ago } from '../data'
import base from './default'
import { nexus } from './nexus'

// Nexus with every switch on: it keeps several conversations, and it watches things.

const talk = (id: string, title: string, minutes: number, answer: string, unread = false) => ({ id, title, updatedAt: ago(minutes), unread, turns: [{ role: 'user' as const, text: title, at: ago(minutes + 1) }, { role: 'assistant' as const, text: answer, at: ago(minutes), messages: [{ kind: 'answer', text: answer, model: 'claude-sonnet-5-6', costUsd: 0.003 }] }] })

const many = {
  ...nexus,
  many: true,
  greeted: true,
  summarizes: true,
  approvals: { ...nexus.approvals, signs: true },
  brief: { head: 'Good morning, Sam. Three things today:', lines: ['Design review with Kim and Lee at 14:00', 'Kim still waits for the new numbers', 'PR #482 has one open comment'] },
  talks: [
    talk('c-numbers', 'What did Kim ask for?', 12, 'Kim asked for the numbers of last week, and for a date to go over them.', true),
    talk('c-trip', 'Find a train to Porto on Friday', 200, 'The 8:39 from Lisbon has aisle seats left. It arrives at 11:44.'),
    talk('c-week', 'Sum up my week', 60 * 26, 'You closed 9 issues and reviewed 14 pull requests.'),
  ],
  vault: {
    view: {
      manager: { kind: '1password', vault: 'Sam’s vault', total: 4 },
      logins: [
        { id: 'l_rail', name: 'Rail Portugal', site: 'rail.example', grant: { kind: 'until', until: ago(-60 * 24 * 9) }, lastUsed: ago(60 * 24 * 2), account: 's•••@example.com' },
        { id: 'l_paper', name: 'Paper and Pens', site: 'paper.example', grant: { kind: 'each_use' }, lastUsed: ago(60 * 24 * 11), flag: 'reused' },
        { id: 'l_air', name: 'Blue Air', site: 'blueair.example', grant: null, lastUsed: null },
      ],
      card: { last4: '4021', state: 'active', spent: '142.00', limit: '500.00', period: 'month' },
      merchants: [
        { id: 'm_paper', merchant: 'Paper and Pens', amount: '60', per: 'order', approval: 'asks_first' },
        { id: 'm_rail', merchant: 'Rail Portugal', amount: null, per: 'booking', approval: 'face_id' },
        { id: 'm_cab', merchant: 'City Cabs', amount: '25', per: 'ride', approval: 'off' },
      ],
      applePay: true,
      asks: [{ id: 'a_air', login: { id: 'l_air', name: 'Blue Air', account: 'Miles ••• 772' }, manager: '1password', site: 'blueair.example', task: 'Check in for the flight to Oslo on Friday', until: ago(-60 * 24 * 7), expiresAt: ago(-25) }],
    },
    uses: [
      { at: ago(60 * 24 * 2), what: 'Rail Portugal: buy a seat to Porto', with: '1Password', approved: 'You, in Nexus', result: 'Done', outcome: 'done' },
      { at: ago(60 * 24 * 4), what: 'Pay City Cabs $18.20', with: 'Nexus card', approved: null, result: 'Refused by your limit', outcome: 'refused' },
    ],
  },
  routines: [],
  watches: [
    { id: 'w1', target: { kind: 'pull', repo: 'acme/docs', number: 482 }, title: 'Move the guides to one page', every: false, cadence: 'often', until: ago(-60 * 24 * 12), tells: ['push'], paused: false, since: ago(600), said: 'Tell me when #482 merges', link: 'https://github.com/acme/docs/pull/482', lastFired: null },
    { id: 'w2', target: { kind: 'spend', over: '50' }, every: true, cadence: 'daily', until: ago(-60 * 24 * 20), tells: ['push', 'thread'], paused: false, since: ago(9000), said: 'Tell me when I spend more than $50 a day', link: 'https://nexus.inc/app/acme/usage', lastFired: { at: ago(1500), from: null, to: '52.10', told: ['push'] } },
    { id: 'w3', target: { kind: 'issue', repo: 'acme/docs', number: 471 }, title: 'Search finds nothing in Safari', every: true, cadence: 'hourly', until: ago(-60 * 24 * 3), tells: ['push'], paused: true, since: ago(20000), said: 'Watch #471', link: 'https://github.com/acme/docs/issues/471', lastFired: null },
  ],
} satisfies Partial<FakeNexus>

export default { ...base, rest: { ...(base as World).rest, nexus: many } } satisfies World
