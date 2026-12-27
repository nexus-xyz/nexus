import type { World } from '../world'
import base from './default'

// An organization that has its team, but no repository and no key of its own.

export default {
  ...base,
  rest: { providerKeys: [], github: { picked: false } },
} satisfies World
