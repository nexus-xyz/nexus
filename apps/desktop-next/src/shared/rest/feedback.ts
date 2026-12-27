import { deviceOf } from '../device'
import { defineRest } from './api'

// Feedback to the Nexus team. Shape: crates/nexus-desktop-services/src/feedback.rs.

export const MAX_FEEDBACK = 4_000
export type FeedbackKind = 'bug' | 'idea' | 'other'

declare module './api' {
  interface RestApi {
    /** `screen`: the view's shape, never a title or an id. */
    'feedback.send': { params: { kind: FeedbackKind; message: string; screen: string; version: string; system: string }; result: void }
  }
}

export default defineRest<'feedback'>({
  'feedback.send': async ({ kind, message, screen, version, system }, rest) => {
    const text = [...message.trim()].slice(0, MAX_FEEDBACK).join('')
    await rest.post('/v1/diagnostics/feedback', { category: kind, message: text, screen, ...deviceOf(version, system) })
  },
})
