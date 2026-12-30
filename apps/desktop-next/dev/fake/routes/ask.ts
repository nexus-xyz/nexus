import { part, Refused, type Routes } from '../routes'
import type { World } from '../world'
import { EMPTY_CHATS } from '../worlds/ask'

export function emptyChat(world: World): string {
  const left = part(world, 'ask', () => EMPTY_CHATS.filter((id) => world.cloud?.sessions?.some(({ row }) => row.id === id)))
  const id = left.shift()
  if (!id) throw new Refused(409, 'no_empty_chat', 'This fake world has no empty chat left. Use ?world=ask.')
  return id
}

export default {
  'POST /v1/chat/sessions': ({ world, body }) => {
    // An incognito chat keeps nothing, so it needs no chat of the world.
    if ((body as { incognito?: boolean } | null)?.incognito) return { id: 'cs_incognito', incognito: true, mode: 'chat', model: 'nexus/auto' }
    const id = emptyChat(world)
    return { id, title: '', mode: 'chat', model: 'nexus/auto', archived: false, messageCount: 0, costUsd: 0 }
  },
  // It answers with the number of turns it was given: those are all that it knows of the chat.
  'POST /v1/chat/sessions/cs_incognito/messages': ({ body }) => {
    const { content, history = [] } = body as { content: string; history?: unknown[] }
    return { messages: [{ role: 'user', content }, { role: 'assistant', content: `Nothing of this is saved. I was sent ${history.length} earlier turns with your message.` }] }
  },
  'DELETE /v1/chat/sessions/cs_incognito': () => ({}),
} satisfies Routes
