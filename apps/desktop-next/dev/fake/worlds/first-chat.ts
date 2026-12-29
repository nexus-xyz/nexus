import { newcomer } from '../newcomer'
import type { World } from '../world'
import signedUp from './signed-up'

/** Somebody new who connected all the places of their work on the steps. */
export default {
  ...signedUp,
  rest: { ...signedUp.rest, connections: ['github', 'slack', 'linear', 'gmail', 'google-calendar', 'google-drive'].map((connector) => ({ connector, ...((newcomer.approvedAs as Record<string, object>)[connector] ?? { account: 'mine', identity: 'sam-dev' }), scope: connector === 'slack' ? 'org' : 'user', status: 'active' })) },
} satisfies World
