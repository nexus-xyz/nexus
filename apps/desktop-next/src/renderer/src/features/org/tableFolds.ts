import type { AgentRun, SessionCounts } from '@shared/rest/analytics'
import { modelName } from '@/lib/format'
import { folded } from '@/lib/folded'
import { count, when } from './format'
import { payer, runAgent } from './runWords'

/** Running is what has no end yet. Gateway counts a session on the day it started, and its end when it comes. */
export const runningCount = (g: SessionCounts) => Math.max(0, g.started - g.succeeded - g.failed - g.interrupted - g.lost)

export const outcomeDone = (g: SessionCounts) => folded([['Succeeded', count(g.succeeded)], ['Failed', count(g.failed)]])

export const outcomeRest = (g: SessionCounts) =>
  folded([['Interrupted', count(g.interrupted)], ['Lost', count(g.lost)], ['Running', count(runningCount(g))]])

/** All the facts of the columns a narrow table folds under the person's name. */
export const runFold = (r: AgentRun, lasted: string, used: string) => [when(r.startedAt), runAgent(r.agent), modelName(r.model), payer(r), lasted, used].join(' · ')
