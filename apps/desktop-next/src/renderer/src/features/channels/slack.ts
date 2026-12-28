import { useQuery } from '@tanstack/react-query'
import type { SlackLink } from '@shared/rest/board'
import { call } from '@/services/platform'

export const useSlack = () => useQuery({ queryKey: ['board', 'slack'], retry: false, staleTime: 60_000, queryFn: () => call('board.slack') })
export const useSlackHistory = () => useQuery({ queryKey: ['board', 'slack-history'], retry: false, staleTime: 300_000, queryFn: () => call('board.slackHistory') })

const EXPIRES = 10 * 60_000

/** Waits for the person to finish in the browser. Undefined: stopped, or the step expired. */
export async function finishSlack(attempt: string, stopped: () => boolean, pause = (ms: number) => new Promise((done) => setTimeout(done, ms))): Promise<SlackLink | undefined> {
  const until = Date.now() + EXPIRES
  for (let wait = 1_000; !stopped() && Date.now() < until; wait = Math.min(wait * 2, 8_000)) {
    await pause(wait)
    if (stopped()) return
    const link = await call('board.slackFinish', { attempt })
    if (link) return link
  }
}
