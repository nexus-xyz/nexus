import { CLOUD, session, text, turn } from '../data'
import type { BoardSeed } from '../routes/board'
import type { World } from '../world'
import usual from './default'

// The ordinary day, in an organization that has channels, and two chats with Nexus.

const updates = [
  'Can we get a second pair of eyes on the quick start?',
  'I can try it on a clean machine after lunch.',
  'Thanks! The install step should take about a minute now.',
  'It works on Linux. I had to reopen the shell to pick up the new path.',
  'Good catch. I’ll add a note under the first command.',
  'The screenshots are in the shared folder too.',
  'I’ll update the captions before we publish.',
  'Captions look good. The keyboard shortcuts are much easier to find now.',
  'Let’s publish tomorrow morning.',
  'I can watch the support channel after it goes live.',
]

export const board: BoardSeed = {
  channels: ['general', 'releases', 'website'],
  sessions: true,
  earlier: [{ root: 'prior', cards: ['answer'] }],
  rooms: [
    { path: 'dm/u_ana-u_sam', members: ['u_ana', 'u_sam'] },
    { path: 'dm/u_kit-u_sam', members: ['u_kit', 'u_sam'] },
  ],
  posts: [
    // Enough old ones for a page before the first.
    ...Array.from({ length: 24 }, (_, i) => ({ channel: 'general', by: i % 2 ? 'u_kit' : 'u_ana', ago: 3000 - i * 10, text: updates[i - (24 - updates.length)] ?? `Standup note ${i + 1}` })),
    { id: 'hello', channel: 'general', by: 'u_ana', ago: 190, text: 'Morning. The new docs are live, tell me what reads badly.', reactions: { eyes: ['nexus:user:u_kit'], thumbs_up: ['nexus:user:u_sam'] } },
    { channel: 'general', by: 'u_kit', re: 'hello', ago: 170, text: 'The quick start is much shorter. Nice.' },
    { channel: 'general', by: 'u_ana', re: 'hello', ago: 160, text: 'Thanks @[nexus:user:u_kit].' },
    { id: 'redirect', channel: 'general', by: 'u_kit', ago: 42, text: '@[nexus:user:u_sam] did the login redirect ship? Run `npm test -- auth` if not.' },
    { channel: 'general', by: 'nexus', ago: 30, text: 'It is in review. All **48 tests** pass.' },
    { channel: 'releases', by: 'u_ana', ago: 1500, text: '0.9 goes out on Thursday.', attachments: [{ id: 'att_1', name: 'notes.pdf', type: 'application/pdf', size: 2048 }] },
    { channel: 'releases', by: 'u_ana', id: 'prior', text: '@nexus summarize the release', ago: 1200 },
    { channel: 'releases', by: 'nexus', re: 'prior', id: 'answer', text: 'The release includes a new search bar.', ago: 1199 },
    { channel: 'dm/u_ana-u_sam', by: 'u_ana', ago: 64, text: 'Can you look at the hero image later?' },
  ],
  incoming: [
    { channel: 'dm/u_kit-u_sam', by: 'u_kit', text: 'Are you free at three?' },
    { channel: 'releases', by: 'u_kit', text: 'Draft notes are up.' },
  ],
}

export default {
  ...usual,
  cloud: {
    ...usual.cloud,
    start: {
      ...usual.cloud.start,
      choices: { ...usual.cloud.start.choices, provider: ['subscription:codex:own'] },
    },
    sessions: [
      ...usual.cloud.sessions,
      session('ch_trip', 'Plan the offsite', { kind: 'chat', where: CLOUD, minutes: 20 }, turn('Where should we go?', text('Somewhere with a train.'))),
      session('ch_name', 'Names for the release', { kind: 'chat', where: CLOUD, minutes: 400 }, turn('Suggest names', text('Three ideas.'))),
    ],
  },
  rest: { board },
} satisfies World
