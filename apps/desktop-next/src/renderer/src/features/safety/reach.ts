import type { Status } from '@/services/core'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'

/** Whether Nexus is out of reach after `kind`. A new try says nothing yet: it stays as it was until one gets through. */
export const downAfter = (was: boolean, kind: Status['kind']): boolean => (kind === 'up' ? false : kind === 'waiting' ? true : was)

/** Whether an agent that an update stopped still waits for the person: it is there, and nothing goes on in it. Its
 *  `state` is the place it runs in, which is up between turns too. */
export const stands = (row: Pick<SessionRow, 'archived' | 'busy' | 'state'> | undefined): boolean => !!row && !row.archived && !row.busy && row.state !== 'starting'

/** The agents that an update really stopped. One that is seen at work went on through it, or goes on again: when it ends,
 *  it is done. 0.16.0-beta.2 and older leave us those too. */
export const stillStopped = <T extends { id: string }>(left: readonly T[], rowOf: (id: string) => Pick<SessionRow, 'busy'> | undefined): T[] => left.filter(({ id }) => !rowOf(id)?.busy)
