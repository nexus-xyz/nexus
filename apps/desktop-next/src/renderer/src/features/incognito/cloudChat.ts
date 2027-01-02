import { navigate } from '@/models/navigation'
import { onScopeReset, samePerson, scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import type { Said } from '@shared/rest/incognito'
import { IDLE_MS } from './rules'

// The incognito chat in Nexus's cloud. Its words are here and nowhere else: Gateway gets the turns before each message
// with it, and keeps none. It goes when it closes, at a sign-out, with a new chat, and after 30 quiet minutes.

interface Chat {
  /** Gateway's id, once it made the chat. */
  session?: string
  model?: string
  turns: Said[]
  sending: boolean
  error?: string
}

export const useChat = scopedStore<Chat>(() => ({ turns: [], sending: false }))

let quiet: ReturnType<typeof setTimeout> | undefined
function stir() {
  clearTimeout(quiet)
  quiet = setTimeout(() => void endChat(), IDLE_MS)
}

/** Whether a chat is open: the sidebar shows its row only then. */
export const chatOpen = (chat: Chat) => !!chat.session || chat.turns.length > 0

/** A new incognito chat with its first message. The one before goes. */
export async function startChat(text: string, model?: string) {
  await endChat()
  useChat.setState({ model, turns: [], sending: false, error: undefined }, true)
  navigate('incognito', {})
  await sendChat(text)
}

export async function sendChat(content: string) {
  const same = samePerson()
  const { turns, model, sending } = useChat.getState()
  if (sending || !content.trim()) return
  const history = turns
  useChat.setState({ turns: [...turns, { role: 'user', content }], sending: true, error: undefined })
  stir()
  try {
    const session = useChat.getState().session ?? (await call('incognito.start', { model }))
    if (!same()) return void call('incognito.end', { session }).catch(() => {})
    useChat.setState({ session })
    const answer = await call('incognito.send', { session, content, model, history })
    if (!same()) return
    useChat.setState((chat) => ({ turns: [...chat.turns, { role: 'assistant', content: answer }], sending: false }))
  } catch (error) {
    if (!same()) return
    // The message stays in the box's place: the person can send it again.
    useChat.setState((chat) => ({ turns: chat.turns.slice(0, -1), sending: false, error: error instanceof Error ? error.message : String(error) }))
  }
}

export const chooseModel = (model: string) => useChat.setState({ model })

/** Deletes the chat in Gateway, and every word of it here. */
export async function endChat() {
  clearTimeout(quiet)
  const { session } = useChat.getState()
  useChat.setState({ turns: [], sending: false }, true)
  if (session) await call('incognito.end', { session }).catch(() => {})
}

// A sign-out makes the store again, so every word goes at once. The token is gone by then: Gateway's row, which holds no
// words, goes with its own 30-minute sweep.
onScopeReset(() => clearTimeout(quiet))
