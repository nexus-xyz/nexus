import { deviceOf } from '../device'
import { defineRest } from './api'

// What Nexus says to this build: notices from its staff, a withdrawn build, and a crash sent back to them.

export interface ClientNotice {
  id: string
  severity: 'info' | 'warning' | 'critical'
  title: string
  message: string
  url?: string
  dismissed: boolean
}
export interface Notices {
  notices: ClientNotice[]
  /** Seconds until the next read: 5 to 60 minutes. */
  after: number
  /** Gateway refuses this version: its words. */
  revoked?: string
}

declare module './api' {
  interface RestApi {
    'notices.list': { params: void; result: Notices }
    'notices.dismiss': { params: { id: string }; result: void }
    /** Shape: crates/nexus-desktop-services/src/crash.rs. */
    'notices.crash': { params: { name: string; message: string; occurredAt: string; version: string; system: string; note: string }; result: void }
  }
}

const RANK = { info: 0, warning: 1, critical: 2 }
type Answer = { enabled?: boolean; pollAfterSeconds?: number; notices?: Partial<ClientNotice>[] }

export default defineRest<'notices'>({
  'notices.list': async (_params, rest) => {
    let answer: Answer
    try {
      answer = await rest.get<Answer>('/v1/client-notices')
    } catch (error) {
      const { status, code, message } = error as { status?: number; code?: string; message: string }
      if (status === 426 && code === 'desktop_revoked') return { notices: [], after: 900, revoked: message }
      // An older Gateway has none.
      if (status === 404) return { notices: [], after: 900 }
      throw error
    }
    const notices = (answer.enabled === false ? [] : (answer.notices ?? [])).flatMap(({ id, severity, title, message, url, dismissed }): ClientNotice[] =>
      id && /^[\w-]{1,64}$/.test(id) && title && message && severity && severity in RANK ? [{ id, severity, title, message, url: url?.startsWith('https://') ? url : undefined, dismissed: dismissed === true }] : [],
    )
    // The most severe first, and Gateway's order among equals.
    return { notices: notices.sort((a, b) => RANK[b.severity] - RANK[a.severity]), after: Math.min(3600, Math.max(300, answer.pollAfterSeconds ?? 900)) }
  },
  'notices.dismiss': async ({ id }, rest) => void (await rest.post(`/v1/client-notices/${encodeURIComponent(id)}/dismiss`, {})),
  'notices.crash': async ({ name, message, occurredAt, version, system, note }, rest) => {
    const at = deviceOf(version, system)
    await rest.post('/v1/diagnostics/feedback', { category: 'crash', message: note.trim().slice(0, 4000), screen: null, ...at, crash: { kind: 'crash', fatal: true, name, message, stack: [], occurredAt, ...at } })
  },
})
