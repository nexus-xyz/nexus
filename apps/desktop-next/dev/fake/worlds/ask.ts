import { CLOUD, session } from '../data'
import type { World } from '../world'
import day from './default'

// The ordinary day, with empty chats for `POST /v1/chat/sessions` to hand out: the fake cannot add one later.

export const EMPTY_CHATS = ['ch_new_1', 'ch_new_2', 'ch_new_3']
export const emptyChats = () => EMPTY_CHATS.map((id) => {
  // As Gateway makes a chat: on the model Nexus picks.
  const made = session(id, '', { kind: 'chat', where: CLOUD, minutes: 1 })
  return { ...made, row: { ...made.row, model: 'nexus/auto' } }
})

export default {
  ...day,
  cloud: { ...day.cloud, sessions: [...(day.cloud?.sessions ?? []), ...emptyChats()] },
} satisfies World
