import type { World } from '../world'
import { ago } from '../data'
import many from './nexus-many'

// Nexus with more sessions than its row lists, one of them with a long title.

const talk = (id: string, title: string, minutes: number) => ({ id, title, updatedAt: ago(minutes), turns: [{ role: 'user' as const, text: title, at: ago(minutes + 1) }, { role: 'assistant' as const, text: 'Done.', at: ago(minutes), messages: [{ kind: 'answer', text: 'Done.', model: 'claude-sonnet-5-6', costUsd: 0.001 }] }] })

const { nexus } = (many as unknown as { rest: { nexus: { talks: unknown[] } } }).rest
const world = many as World

export default {
  ...world,
  rest: {
    ...world.rest,
    nexus: { ...nexus, talks: [talk('c-long', 'Compare the three offers for the office move and say which one is cheapest over two years', 5), ...nexus.talks, talk('c-mail', 'Write the reply to Ana', 60 * 30)] },
  },
} satisfies World
