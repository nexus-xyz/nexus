import type { LocalBotTurns } from '@shared/contract'
import type { StoredEvent } from '@shared/nexus-kit/protocol/types'
import type { Run, RunSteps } from '@shared/rest/bots'

// A local bot's turns run in one session of the engine on its owner's computer. The server knows them only by markers, so
// this computer says where each turn is in that session, and its steps are read there, as a cloud turn's are on its machine.

/** The runs, each turn with its place in the bot's session on this computer when it ran here. */
export function withLocalTurns(runs: readonly Run[], here: LocalBotTurns | null | undefined): Run[] {
  if (!here) return [...runs]
  return runs.map((run) => {
    const place = run.turn && here.turns[run.id]
    return place ? { ...run, turn: { ...run.turn!, session: here.session, generation: here.generation, start: place.start, ...(place.end !== undefined && { end: place.end }) } } : run
  })
}

/** A page of the engine's events as a run's steps. `head`: the session's last seq. */
export function stepsOf(events: readonly StoredEvent[], head: number): RunSteps {
  return { kind: 'read', events: events.map(({ seq, at, event }) => ({ seq, at: Date.parse(at) || 0, body: event as unknown as Record<string, unknown> })), more: (events.at(-1)?.seq ?? head) < head }
}
