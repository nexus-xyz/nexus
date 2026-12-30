import { eventsOfChat } from '../../cloud-read/chat'
import type { EventBody, StoredEvent } from '../../nexus-kit/protocol/types'
import { list, num, obj, type Obj, str } from '../read'

// What Gateway keeps of a shared session, as the events that a transcript reads.

const pictures = (value: unknown) => list(value).filter((one) => str(one.mediaType).startsWith('image/')).map((one) => ({ id: str(one.id), mediaType: str(one.mediaType), ...(str(one.name) && { name: str(one.name) }) }))

/** The places in the code that an answer names as [1], [2]. */
function withSources(message: Obj): Obj {
  const sources = list(message.citations).map((one) => `- [${num(one.n) ?? ''}] ${[str(one.repo), str(one.page), str(one.section)].filter(Boolean).join(' · ')}`)
  return sources.length ? { ...message, content: `${str(message.content)}\n\n${sources.join('\n')}` } : message
}

function ofChat(messages: readonly Obj[]): StoredEvent[] {
  // A picture is drawn, so the note that a file was there stays for files alone.
  const isFile = (one: Obj) => !str(one.mediaType).startsWith('image/')
  const events = eventsOfChat(messages.map((one) => ({ ...withSources(one), attachments: list(one.attachments).filter(isFile) })))
  // The same ones that eventsOfChat leaves out.
  const asked = messages.filter((one) => one.role === 'user' && one.rewound !== true && !Number.isNaN(Date.parse(str(one.createdAt))))
  let at = 0
  return events.map((one) => {
    if (one.event.kind !== 'user') return one
    const images = pictures(asked[at++]?.attachments)
    return images.length ? { ...one, event: { ...one.event, images } } : one
  })
}

/** An agent's own log. It names its pictures by id, and lists them beside. */
function ofAgent(log: Obj): StoredEvent[] {
  const kept = new Map(pictures(log.images).map((one) => [one.id, one]))
  const all = list(log.events)
  const answered = new Set(all.flatMap((one) => (one.kind === 'approvalResolved' ? [str(one.requestId)] : [])))
  let last = num(log.startedAt) ?? 0
  return all
    // Nobody can answer it here.
    .filter((one) => one.kind !== 'approval' || answered.has(str(one.requestId)))
    .map((one, n) => {
      last = num(one.at) ?? last
      const { images, ...event } = one
      const shown = (Array.isArray(images) ? images : []).flatMap((id) => kept.get(String(id)) ?? [])
      return { seq: n + 1, at: new Date(last).toISOString(), turn: null, event: { ...event, ...(shown.length && { images: shown }) } as unknown as EventBody }
    })
}

export const eventsOfShared = (answer: Obj): StoredEvent[] => (answer.kind === 'session' && answer.session ? ofAgent(obj(answer.session)) : ofChat(list(answer.messages)))
