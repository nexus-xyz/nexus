import type { World } from '../world'
import base from './default'

// An account at a service that stopped working: Reconnect.

export default { ...base, approves: 1_200, rest: { browser: { account: 'a1', identity: 'sam@example.com' }, connections: [{ connector: 'linear', account: 'a1', identity: 'sam@example.com', scope: 'user', status: 'needs_reconnect' }] } } satisfies World
