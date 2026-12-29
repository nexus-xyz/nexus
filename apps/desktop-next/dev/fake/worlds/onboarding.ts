import type { World } from '../world'
import newcomer from './newcomer'
import signedUp from './signed-up'

// The empty computer and the new account, before either has a session.
// On the website only offer the plan that can approve itself without pasting a real token.
export default {
  ...newcomer,
  signedIn: true,
  rest: { ...newcomer.rest, following: new Set<string>(), nexus: { ...signedUp.rest.nexus, notes: [], links: [] }, planLogins: { chatgpt: 'on' }, github: { picked: false, approve: true } },
} satisfies World
