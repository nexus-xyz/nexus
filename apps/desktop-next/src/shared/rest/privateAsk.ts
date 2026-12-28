// "Ask Nexus privately" beside a channel: one question to the person's own agent, which answers only them and can post
// nothing. The call runs where the token is, the host process or a browser on the fake.
import { defineLater } from './api'

declare module './api' {
  interface RestApi {
    /** Whether there is an agent to ask. */
    'privateAsk.available': { params: void; result: boolean }
    /** `conversation`: the one the last answer named, for a follow-up. */
    'privateAsk.ask': { params: { message: string; conversation?: string }; result: { conversation: string; text: string; model: string } }
  }
}

export default defineLater<'privateAsk'>(
  { 'privateAsk.available': true, 'privateAsk.ask': true },
  // Only a channel needs these.
  async () => (await import('./privateAsk/calls')).default,
)
