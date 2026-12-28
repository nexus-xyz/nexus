import type { World } from '../world'
import share from './share'

// The same, in an organization that has no public links, and lets nobody outside continue a session.

export default {
  ...share,
  rest: {
    ...share.rest,
    orgSettings: {
      'artifacts.external': 'named',
      'artifacts.external.who': 'everyone',
      'artifacts.external.continue': false,
      'artifacts.external.domains': { allow: ['partner.example'], deny: [] },
      'artifacts.external.expiry': { maxDays: 30, required: true },
    },
  },
} satisfies World
