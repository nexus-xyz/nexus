import { CLOUD, session, START, text, turn } from '../data'
import type { World } from '../world'
import conversation from './conversation'

// Sessions of the cloud with no project, and how each is shared (`rest.chatShares`, dev/fake/routes/chat.ts).

const chat = (id: string, title: string, minutes: number, ...said: string[]) => session(id, title, { kind: 'chat', where: CLOUD, minutes }, said.flatMap((words) => turn(words, text('Somewhere with a train.'))))
const at = (hours: number) => new Date(START - hours * 3_600_000).toISOString()
const later = (days: number) => new Date(Date.now() + days * 86_400_000).toISOString()

export default {
  ...conversation,
  cloud: {
    ...conversation.cloud,
    sessions: [chat('ch_trip', 'Plan the offsite', 20, 'Where should we go?'), chat('ch_link', 'Compare the train passes', 40, 'Which pass is cheapest?', 'And for five people?'), chat('ch_mail', 'Agenda for the partners', 60, 'Write the agenda')],
  },
  rest: {
    chatShares: {
      ch_link: [
        { id: 'art_c1', version: 1, status: 'active', audience: { kind: 'org' }, allowContinue: true, messageCount: 2, createdAt: at(30) },
        { id: 'art_c2', version: 2, status: 'active', audience: { kind: 'public' }, allowContinue: false, messageCount: 2, createdAt: at(5), expiresAt: later(12), opens: 14, reports: 1, people: [] },
      ],
      ch_mail: [
        {
          id: 'art_m1',
          version: 1,
          status: 'active',
          audience: { kind: 'external', people: ['kim@partner.example', 'lee@partner.example'] },
          allowContinue: false,
          messageCount: 2,
          createdAt: at(20),
          opens: 3,
          reports: 0,
          people: [
            { email: 'kim@partner.example', status: 'granted', opens: 3, lastOpenedAt: at(2) },
            { email: 'lee@partner.example', status: 'granted', opens: 0 },
            { email: 'jo@partner.example', status: 'requested', opens: 0, requestedAt: at(1), message: 'Kim sent me here.' },
          ],
        },
      ],
    },
  },
} satisfies World
