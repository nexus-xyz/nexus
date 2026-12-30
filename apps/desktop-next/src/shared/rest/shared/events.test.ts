import { describe, expect, it } from 'vitest'
import { eventsOfShared } from './events'

const at = '2026-12-10T10:00:00Z'
const kinds = (answer: object) => eventsOfShared(answer as Record<string, unknown>).map(({ event }) => event.kind)

describe('eventsOfShared', () => {
  it('gives each question of a chat its own pictures, and says that a file was there', () => {
    const events = eventsOfShared({
      messages: [
        { id: 'm0', role: 'user', content: 'Taken back', rewound: true, createdAt: at, attachments: [{ id: 'att_0', type: 'image', mediaType: 'image/png' }] },
        { id: 'm1', role: 'user', content: 'First', createdAt: at },
        { id: 'm2', role: 'assistant', content: 'One', status: 'complete', createdAt: at },
        { id: 'm3', role: 'user', content: 'Second', createdAt: at, attachments: [{ id: 'att_1', type: 'image', mediaType: 'image/png' }, { id: 'att_2', type: 'file', name: 'costs.csv', mediaType: 'text/csv' }] },
      ],
    })
    const asked = events.filter(({ event }) => event.kind === 'user')
    expect(asked.map(({ event }) => event.images)).toEqual([undefined, [{ id: 'att_1', mediaType: 'image/png' }]])
    expect(events.filter(({ event }) => event.kind === 'notice').map(({ event }) => event.text)).toEqual(['Attached: costs.csv'])
  })

  it('names the places that an answer cites', () => {
    const [, , said] = eventsOfShared({ messages: [{ id: 'm1', role: 'user', content: 'Where?', createdAt: at }, { id: 'm2', role: 'assistant', content: 'Here [1].', status: 'complete', createdAt: at, citations: [{ n: 1, repo: 'acme/web', page: 'Sign-up', section: 'Emails' }] }] })
    expect(said!.event.text).toBe('Here [1].\n\n- [1] acme/web · Sign-up · Emails')
  })

  it("keeps an agent's own log, with its pictures and with only the approvals that somebody answered", () => {
    const session = {
      startedAt: Date.parse(at),
      images: [{ id: 'img_1', mediaType: 'image/png', name: 'after.png' }],
      events: [
        { kind: 'user', text: 'Fix it', images: ['img_1', 'img_gone'] },
        { kind: 'approval', requestId: 'r1', toolUseId: 't1' },
        { kind: 'approvalResolved', requestId: 'r1', decision: 'allow' },
        { kind: 'approval', requestId: 'r2', toolUseId: 't2' },
        { kind: 'text', id: 'x', text: 'Done', at: Date.parse(at) + 5000 },
      ],
    }
    expect(kinds({ kind: 'session', session })).toEqual(['user', 'approval', 'approvalResolved', 'text'])
    const events = eventsOfShared({ kind: 'session', session })
    expect(events.map(({ seq }) => seq)).toEqual([1, 2, 3, 4])
    expect(events[0]!.event.images).toEqual([{ id: 'img_1', mediaType: 'image/png', name: 'after.png' }])
    expect(events[3]!.at).toBe('2026-12-10T10:00:05.000Z')
  })
})
