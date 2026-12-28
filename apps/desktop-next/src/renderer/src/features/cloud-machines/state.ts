import type { CloudMachine } from '@shared/rest/cloud'

// What the first load needs of a machine's state. What it says to the person is in ./words.ts. Pure.

/** Coming up: read it again soon. */
export const isComing = ({ state }: CloudMachine) => ['queued', 'creating', 'starting', 'waking'].includes(state)

/** How long the whole start took. Undefined until the agent started. */
export function startTook({ start }: CloudMachine): number | undefined {
  const last = start?.at(-1)
  return last?.kind === 'agent' && last.to !== undefined ? last.to - start![0]!.from : undefined
}
/** The minutes that the person's starts take: the middle one of the last three. Undefined with fewer. */
export const usualMinutes = (took: readonly number[]) => (took.length < 3 ? undefined : Math.max(1, Math.round([...took.slice(-3)].sort((a, b) => a - b)[1]! / 60_000)))

/** What an answer to the agent says on its way. A machine that is not up wakes for it first, which can take a minute. */
export const sendingOf = (machine: CloudMachine | null | undefined) => (machine && ['sleeping', 'stopping', 'starting', 'waking', 'queued'].includes(machine.state) ? 'Waking the machine, then sending…' : 'Sending…')
