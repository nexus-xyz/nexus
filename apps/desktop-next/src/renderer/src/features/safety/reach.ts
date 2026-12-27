import type { Status } from '@/services/core'

/** Whether Nexus is out of reach after `kind`. A new try says nothing yet: it stays as it was until one gets through. */
export const downAfter = (was: boolean, kind: Status['kind']): boolean => (kind === 'up' ? false : kind === 'waiting' ? true : was)
