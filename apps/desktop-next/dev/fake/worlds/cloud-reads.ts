import { ago, asks, CLOUD, session, text, tool, turn, turnStart, user } from '../data'
import type { World } from '../world'
import day from './default'

const chat = (id: string, title: string, minutes: number, asked: string, answer: string, more: object = {}) => ({
  id,
  title,
  createdAt: ago(minutes + 1),
  updatedAt: ago(minutes),
  messages: [
    { id: `${id}_q`, sessionId: id, role: 'user', content: asked, status: 'complete', createdAt: ago(minutes + 1) },
    { id: `${id}_a`, sessionId: id, role: 'assistant', content: answer, status: 'complete', costUsd: 0.01, createdAt: ago(minutes), sources: [{ query: 'time zones in JavaScript', title: 'Temporal', url: 'https://tc39.es/proposal-temporal/' }] },
  ],
  ...more,
})

/** Gateway does not offer the core protocol to anybody: the person's cloud sessions are listed, and only to read. */
export default {
  ...day,
  coreOff: true,
  keepsHistory: true,
  cloud: {
    ...day.cloud,
    sessions: [
      ...day.cloud.sessions,
      session('cs_search', 'Add search to the docs', { project: 'pr_docs', where: CLOUD, minutes: 4 }, [user('Add search to the docs'), turnStart('t_search'), text('The index comes first, then the box.'), ...tool('Bash', { command: 'npm run build:index' })]),
      session('cs_deps_docs', 'Update the docs dependencies', { project: 'pr_docs', where: CLOUD, minutes: 9 }, [user('Update them'), turnStart('t_deps'), ...asks('Bash', { command: 'npm install' })]),
      session('cs_old', 'Rename the guides', { project: 'pr_docs', where: { kind: 'cloud', machine: 'gone' }, minutes: 60 * 24 * 40, state: 'stopped' }, turn('Rename them', text('Done.'))),
    ],
  },
  rest: { chats: [chat('chs_zones', 'Time zones in JavaScript', 90, 'How do I add a day across a clock change?', 'Use `Temporal`: `add({ days: 1 })` keeps the wall clock.')] },
} satisfies World
