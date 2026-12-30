import type { EventBody } from '../nexus-kit/protocol/types'
import { list, num, obj, str, strings } from '../rest/read'
import { cardsOf, consentOf, holdOf, type NexusCard, rememberedOf, safeUrl, seenOf, type Write, writeOf } from './cards'
import { proposalOf } from './routines'

// What Nexus answered, as the events a session's transcript is made of. `nexusCard` and `nexusSources` are ours: the
// core protocol has no words for them.

export interface Said {
  events: EventBody[]
  /** What waits for the person's yes. */
  writes: Write[]
  costUsd?: number
}

const event = (kind: string, more: object): EventBody => ({ kind, ...more }) as EventBody
export const cardEvent = (id: string, card: NexusCard) => event('nexusCard', { id, card })
/** What it saw in one turn is one card, which grows while it looks. */
export const seenId = (turn: string) => `${turn}:seen`
export const notice = (text: string) => event('notice', { text })

/** `id`: names this answer. Its first text takes `${id}:0`, the id that its words streamed under. */
export function saidOf(messages: unknown, id: string): Said {
  const events: EventBody[] = []
  const writes: Write[] = []
  let costUsd: number | undefined
  let texts = 0
  let cards = 0
  const text = (words: string) => void (words.trim() && events.push(event('text', { id: `${id}:${texts++}`, text: words, parent: null })))
  const card = (one: NexusCard) => void events.push(cardEvent(`${id}:c${cards++}`, one))
  for (const message of list(messages)) {
    const words = str(message.text)
    switch (message.kind) {
      case 'answer': {
        const seen = seenOf(message.seen)
        if (seen.length) events.push(cardEvent(seenId(id), { type: 'seen', seen }))
        text(words)
        if (str(message.model) && message.model !== 'none') events.push(event('usage', { model: str(message.model) }))
        costUsd = (costUsd ?? 0) + (num(message.costUsd) ?? 0)
        const sources = list(message.sources).flatMap((one) => (safeUrl(one.url) ? [{ url: safeUrl(one.url)!, title: str(one.title) || str(one.url) }] : []))
        if (sources.length) events.push(event('nexusSources', { sources }))
        for (const one of list(message.pages)) if (/^pag_[\w-]+$/.test(str(one.id))) events.push(...pageCall(`${id}:p${cards++}`, str(one.id), str(one.title)))
        cardsOf(message).forEach(card)
        break
      }
      case 'pending_action': {
        const write = writeOf(message)
        if (!write) {
          // Nothing here can answer it, and it must not go unseen.
          events.push(notice(str(message.detail) || 'Nexus needs your approval. Open the request on the Nexus website.'))
          break
        }
        writes.push(write)
        events.push(cardEvent(write.card, { type: 'write', write, state: 'waiting' }))
        break
      }
      case 'refused':
        card({ type: 'refused', text: str(message.detail) || "Nexus couldn't do that.", url: safeUrl(message.billingUrl), consent: consentOf(message.consent) })
        break
      case 'notice': {
        const hold = holdOf(message.hold)
        const notes = message.topic === 'memory' && message.state === 'remembered' ? rememberedOf([message.note]) : []
        if (hold) card({ type: 'held', text: words, hold })
        else if (notes.length) card({ type: 'remembered', notes })
        else if (message.topic === 'routines' && message.state === 'proposed' && proposalOf(message.routine)) card({ type: 'routine', proposal: proposalOf(message.routine)!, text: words })
        else if (message.topic === 'watches' && message.state === 'proposed' && message.watch) card({ type: 'watch', proposal: obj(message.watch), text: words })
        else text(words)
        break
      }
      case 'memories': {
        const notes = list(message.notes).map((one) => str(one.text)).filter(Boolean)
        text(message.enabled === false ? 'Memory is off: Nexus remembers nothing about you.' : notes.length ? ['In memory:', ...notes.map((one) => `- ${one}`)].join('\n') : 'Nothing in memory yet. Say “Remember that…” to add something.')
        break
      }
      case 'forgotten': {
        const notes = strings(message.notes)
        const count = num(message.count) ?? 0
        text(notes.length ? ['Deleted from memory:', ...notes.map((one) => `- ${one}`)].join('\n') : `Deleted ${count} ${count === 1 ? 'note' : 'notes'}.`)
        break
      }
      case 'insight': {
        const url = safeUrl(message.url)
        if (url) card({ type: 'link', text: words, url })
        else text(words)
        break
      }
      case 'error':
        events.push(event('error', { text: message.cut === true ? CUT : "Nexus didn't answer." }))
    }
  }
  return { events, writes, costUsd }
}

export const CUT = 'The answer stopped before it finished. Ask again to get a new one.'

/** A page Nexus made, as the call that publishes one: the transcript has a card for those already. */
const pageCall = (id: string, page: string, title: string): EventBody[] => [
  event('tool', { id, name: 'mcp__nexus__createPage', input: { title }, parent: null }),
  event('toolResult', { id, output: JSON.stringify({ page: { id: page, title } }), isError: false, truncated: false, parent: null }),
]
