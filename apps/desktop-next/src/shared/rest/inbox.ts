import { GatewayError } from '../gateway'
import { defineRest } from './api'
import { bool, list, num, obj, query, seg, str } from './read'

export interface InboxSource {
  type: string
  action: string
  outcome: string
  artifactId: string
  promotionId: string
  approvalId: string
  appId: string
  meetingId: string
}
export interface Notification {
  id: string
  kind: string
  group: string
  text: string
  subject: { type: string; id: string }
  sources: InboxSource[]
  count: number
  read: boolean
  at: string
}
export interface NotificationPage {
  items: Notification[]
  nextCursor: string
  /** This Gateway keeps no inbox for the person (404 or 403). */
  unavailable?: boolean
}

declare module './api' {
  interface RestApi {
    'inbox.list': { params: { cursor?: string; unread?: boolean }; result: NotificationPage }
    'inbox.mark': { params: { id: string; mark: 'read' | 'done' }; result: void }
  }
}

const item = (value: unknown): Notification => {
  const o = obj(value)
  const subject = obj(o.subject)
  return {
    id: str(o.id),
    kind: str(o.kind),
    group: str(o.group),
    text: str(o.subjectText),
    subject: { type: str(subject.type), id: str(subject.id) },
    sources: list(o.sources).map((s) => ({ type: str(s.type), action: str(s.action), outcome: str(s.outcome), artifactId: str(s.artifactId), promotionId: str(s.promotionId), approvalId: str(s.approvalId), appId: str(s.appId), meetingId: str(s.meetingId) })),
    count: num(o.count) || 1,
    read: bool(o.readAt) || !!str(o.readAt),
    at: str(o.updatedAt) || str(o.createdAt),
  }
}

export default defineRest<'inbox'>({
  'inbox.list': async ({ cursor, unread }, rest) => {
    let page
    try {
      page = obj(await rest.get(`/v1/notifications${query({ cursor, unread: unread ? 'true' : undefined })}`))
    } catch (error) {
      if (error instanceof GatewayError && (error.status === 404 || error.status === 403)) return { items: [], nextCursor: '', unavailable: true }
      throw error
    }
    return { items: list(page.items).map(item).filter((i) => i.id), nextCursor: str(page.nextCursor) }
  },
  'inbox.mark': async ({ id, mark }, rest) => {
    await rest.post(`/v1/notifications/${seg(id)}/${mark === 'read' ? 'read' : 'done'}`)
  },
})
