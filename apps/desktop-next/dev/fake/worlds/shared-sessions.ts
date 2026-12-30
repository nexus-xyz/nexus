import { START } from '../data'
import type { World } from '../world'
import base from './ask'

// Sessions that colleagues shared: a chat with a picture and a source, an agent's own log, and one from another organization.

const at = (hours: number) => new Date(START - hours * 3_600_000).toISOString()
const ana = { name: 'Ana Lima', email: 'ana@example.com' }
const share = (id: string, title: string, hours: number, extra: object) => ({ id, sessionId: `ses_${id}`, version: 1, latest: true, title, author: ana, mine: false, external: false, variant: 'member', status: 'active', audience: { kind: 'org' }, allowContinue: true, createdAt: at(hours), hiddenSources: 0, messages: [], ...extra })
const says = (id: string, role: string, hours: number, content: string, extra: object = {}) => ({ id, role, status: 'complete', content, createdAt: at(hours), ...extra })
const step = (minute: number, kind: string, more: object) => ({ kind, at: START - 26 * 3_600_000 + minute * 60_000, parent: null, ...more })

const chat = share('art_chat', 'Why sign-up is slow', 30, {
  version: 1,
  latest: false,
  versions: [
    { id: 'art_chat2', version: 2, status: 'active', audience: 'org', createdAt: at(4) },
    { id: 'art_chat', version: 1, status: 'active', audience: 'org', createdAt: at(30) },
  ],
  models: ['anthropic/claude-sonnet-5-6'],
  costUsd: 0.42,
  hiddenSources: 1,
  messages: [
    says('m1', 'user', 31, 'Why does sign-up take 8 seconds? This is what people see.', { attachments: [{ id: 'att_1', type: 'image', mediaType: 'image/webp', name: 'sign-up.webp', bytes: 41_000 }] }),
    says('m2', 'assistant', 30.99, 'The welcome email goes out **before** the answer [1], so everybody waits for the mail server.\n\n```ts\nawait reply(res)\nvoid send(email)\n```\n\nSend it after the reply and sign-up takes about 300 ms.', { citations: [{ n: 1, repo: 'acme/web', page: 'Sign-up', section: 'Emails', slug: 'sign-up', path: 'sign-up#emails', runId: 'run_1' }] }),
    says('m3', 'user', 30.5, 'What if the email fails then?'),
    says('m4', 'assistant', 30.49, 'Put it in the queue. It tries again by itself, and nobody at the sign-up page notices.'),
  ],
})
const newer = share('art_chat2', 'Why sign-up is slow', 4, { version: 2, models: ['anthropic/claude-sonnet-5-6'], messages: [says('m1', 'user', 5, 'Why does sign-up take 8 seconds?'), says('m2', 'assistant', 4.9, 'It waits for the mail server. The fix is out since today.')] })
const run = share('art_run', 'Send the welcome email later', 25, {
  kind: 'session',
  models: ['anthropic/claude-opus-5-6'],
  costUsd: 1.18,
  session: {
    format: 1,
    source: 'desktop',
    agent: 'claude',
    model: 'claude-opus-5-6',
    startedAt: START - 26 * 3_600_000,
    thinking: false,
    images: [{ id: 'img_1', mediaType: 'image/webp', bytes: 41_000, name: 'sign-up.webp' }],
    events: [
      step(0, 'turnStart', { turnId: 't1' }),
      step(0, 'user', { text: 'Send the welcome email after the reply. This is the page.', images: ['img_1'] }),
      step(1, 'tool', { id: 'c1', name: 'Read', input: { file_path: '~/acme/web/src/sign-up.ts' } }),
      step(1, 'toolResult', { id: 'c1', output: 'export async function signUp(req, res) {\n  await send(email)\n  return reply(res)\n}' }),
      step(2, 'tool', { id: 'c2', name: 'Edit', input: { file_path: '~/acme/web/src/sign-up.ts', old_string: '  await send(email)\n  return reply(res)', new_string: '  await reply(res)\n  void queue(email)' } }),
      step(2, 'approval', { requestId: 'r1', toolUseId: 'c2', tool: 'Edit', input: {} }),
      step(3, 'approvalResolved', { requestId: 'r1', decision: 'allow' }),
      step(3, 'toolResult', { id: 'c2', output: 'Updated.' }),
      step(4, 'tool', { id: 'c3', name: 'Bash', input: { command: 'npm test', description: 'Run the tests' } }),
      step(5, 'toolResult', { id: 'c3', output: '42 passed' }),
      step(6, 'text', { id: 'x1', text: 'The email goes to the queue after the reply. Sign-up takes **310 ms** now, and all 42 tests pass.' }),
      step(6, 'turnEnd', { turnId: 't1', status: 'completed', durationMs: 360_000 }),
    ],
  },
})
const outside = share('art_out', 'How we plan a launch', 50, { author: { name: 'Kim Berg' }, external: true, variant: 'external', organization: 'Northwind', audience: { kind: 'external' }, allowContinue: false, models: ['anthropic/claude-sonnet-5-6'], messages: [says('m1', 'user', 51, 'How do we plan a launch?'), says('m2', 'assistant', 50.9, 'Pick the day last. First write down what has to be true.')] })

export default { ...base, rest: { pages: [], sharedByMe: [], sharedWithMe: [newer, chat, run, outside] } } satisfies World
