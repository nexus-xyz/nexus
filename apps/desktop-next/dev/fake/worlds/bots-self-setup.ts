import type { FakeBots, FakeRun } from '../routes/bots'
import { previewOf } from '../routes/bots'
import { ago, START, text, turnEnd } from '../data'
import type { World } from '../world'
import setup from './bots-setup'

// A bot that sets itself up by talking. Its chat has a proposal that waits, with when its triggers would fire; one that
// it applied by itself and can still be undone; one accepted so long ago that it can't be; one the person turned down;
// one undone; one a newer one replaced, and one in a state this app does not know. Nexus proposes a new bot.

const was = setup.rest.bots as FakeBots
const said = (id: string, minutes: number, message: string, answer: string): FakeRun => ({ id, status: 'done', attempt: 1, queuedAt: ago(minutes), startedAt: ago(minutes - 0.2), endedAt: ago(minutes - 1), spendMicros: 40_000, source: 'chat', message, outcomeLine: answer, sessions: [{ id: `cs_${id}`, role: 'run', attempt: 1 }] })
const log = (message: string, answer: string) => [{ kind: 'user', text: message }, { kind: 'turnStart', turnId: 't' }, text(answer), turnEnd('t')]
const MINUTE = 60_000
const at = (minutes: number) => START - minutes * MINUTE

const asks = {
  addTriggers: [
    { kind: 'time', prompt: 'Read the quick start, and check each command in it.', schedule: { cron: '0 9 * * 1-5' } },
    { kind: 'github', prompt: 'Check the pages that the push touches.', filter: { kind: 'push', ref: 'refs/heads/main', repo: 'acme/docs' } },
    { kind: 'slack', prompt: 'Answer when somebody reports a broken page.', filter: { channel: 'C0ENG', kind: 'mention' } },
  ],
}
const links = { id: 'btr_links', kind: 'time', prompt: 'Check every link of the docs.', schedule: { cron: '0 2 * * *', timezone: 'UTC' }, enabled: true, allowedSenders: [] }
const runs = [
  said('brun_d7', 4, 'Check the quick start each weekday morning, each push to main, and when someone asks in #engineering', 'Here is what I understood.'),
  said('brun_d6', 30, 'Check the links each night', 'Done. I check the links each night at 02:00.'),
  said('brun_d5', 60 * 2, 'Read the changelog every Monday', 'Here is what I understood.'),
  said('brun_d4', 60 * 3, 'Also look at the API pages every hour', 'Here is what I understood.'),
  said('brun_d3', 60 * 6, 'Post what you find in #general', 'Here is what I understood.'),
  said('brun_d2', 60 * 7, 'Check the guides on Fridays', 'Here is what I understood.'),
  said('brun_d1', 60 * 8, 'Check the guides on Thursdays', 'Here is what I understood.'),
]
const nexusRun = said('brun_n1', 12, 'Make me a bot that writes the release notes every Friday', 'I can make a bot for that. Here it is.')
const time = (prompt: string, schedule: object) => ({ addTriggers: [{ kind: 'time', prompt, schedule }] })

export default {
  ...setup,
  rest: {
    ...setup.rest,
    bots: {
      ...was,
      runs: { ...was.runs, bot_docs: runs, bot_nexus: [nexusRun] },
      logs: {
        ...was.logs,
        ...Object.fromEntries([...runs, nexusRun].map((run) => [`cs_${run.id}`, log(String(run.message), String(run.outcomeLine))])),
      },
      triggers: { ...was.triggers, bot_docs: [links] },
      setups: {
        bot_docs: [
          { id: 'bsp_open', runId: 'brun_d7', state: 'open', outdated: false, change: asks, preview: previewOf(asks, START), createdAt: at(3), settledAt: null },
          { id: 'bsp_applied', runId: 'brun_d6', state: 'applied', outdated: false, change: time('Check every link of the docs.', { cron: '0 2 * * *' }), createdAt: at(29), settledAt: at(29), undoUntil: at(29) + 24 * 60 * MINUTE, before: { job: 'Find what the docs say wrong.', projects: [], triggers: [] } },
          { id: 'bsp_old', runId: 'brun_d5', state: 'accepted', outdated: false, change: time('Read the changelog.', { cron: '0 9 * * 1' }), createdAt: at(119), settledAt: at(118), undoUntil: at(60) },
          { id: 'bsp_undone', runId: 'brun_d4', state: 'undone', outdated: false, change: time('Read the API pages.', { everySeconds: 3600 }), createdAt: at(179), settledAt: at(170) },
          { id: 'bsp_no', runId: 'brun_d3', state: 'rejected', outdated: false, change: { addTriggers: [{ kind: 'slack', prompt: 'Post what you found.', filter: { channel: 'C0DEPLOY', kind: 'message' } }] }, createdAt: at(359), settledAt: at(355) },
          { id: 'bsp_later', runId: 'brun_d2', state: 'withdrawn' as 'open', outdated: false, change: time('Check the guides.', { cron: '0 9 * * 5' }), createdAt: at(419), settledAt: at(410) },
          { id: 'bsp_replaced', runId: 'brun_d1', state: 'replaced', outdated: false, change: time('Check the guides.', { cron: '0 9 * * 4' }), createdAt: at(479), settledAt: at(419) },
        ],
      },
      newBots: [
        {
          id: 'bnp_notes',
          fromBotId: 'bot_nexus',
          runId: 'brun_n1',
          state: 'open',
          name: 'Friday notes',
          job: 'Each Friday, write the release notes from the pull requests that merged this week. Post them in #deploys.',
          projects: ['pr_docs'],
          triggers: [{ kind: 'time', prompt: 'Write the release notes of this week.', schedule: { cron: '0 16 * * 5' } }],
          runtime: { agent: 'claude-code' },
          createdAt: at(11),
          settledAt: null,
        },
      ],
    } satisfies FakeBots,
  },
} satisfies World
