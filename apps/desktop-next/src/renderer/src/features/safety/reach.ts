import type { Status } from '@/services/core'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'

/** Whether Nexus is out of reach after `kind`. A new try says nothing yet: it stays as it was until one gets through. */
export const downAfter = (was: boolean, kind: Status['kind']): boolean => (kind === 'up' ? false : kind === 'waiting' ? true : was)

/** Whether an agent that an update stopped still waits for the person: it is there, and nothing goes on in it. Its
 *  `state` is the place it runs in, which is up between turns too. */
export const stands = (row: Pick<SessionRow, 'archived' | 'busy' | 'state'> | undefined): boolean => !!row && !row.archived && !row.busy && row.state !== 'starting'
