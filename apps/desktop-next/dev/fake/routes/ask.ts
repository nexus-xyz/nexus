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
  'POST /v1/chat/sessions': ({ world }) => {
    const id = emptyChat(world)
    return { id, title: '', mode: 'chat', model: 'nexus/auto', archived: false, messageCount: 0, costUsd: 0 }
  },
} satisfies Routes
