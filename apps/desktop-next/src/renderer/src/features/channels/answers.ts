import type { ThreadSession } from '@shared/threadPlans'
import { onScopeReset, samePerson, scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { refresh } from './board'

// A Channels event normally brings the edit first. A starter also delivers missed answers
// through the dedicated endpoint, even if they switch channels while Nexus works.
const jobs = new Map<string, { id: string; stop?: () => void }>()
export const useAnswerErrors = scopedStore<Record<string, string | undefined>>(() => ({}))
onScopeReset(() => {
  for (const job of jobs.values()) job.stop?.()
  jobs.clear()
})

export function followAnswers(link: ThreadSession, retry = false) {
  const { root, id } = link
  const active = jobs.get(root)
  if (!id || !link.pending) {
    active?.stop?.()
    jobs.delete(root)
    if (useAnswerErrors.getState()[root]) useAnswerErrors.setState({ [root]: undefined })
    return
  }
  if (active?.id === id && !retry) return
  active?.stop?.()
  jobs.delete(root)
  if (!retry && useAnswerErrors.getState()[root]) return
  const job: { id: string; stop?: () => void } = { id }
  const current = samePerson()
  const here = () => current() && jobs.get(root) === job
  const finish = (error?: string) => {
    if (!here()) return
    jobs.delete(root)
    useAnswerErrors.setState({ [root]: error })
  }
  const wait = (seconds: number) => new Promise<void>((done) => {
    const timer = setTimeout(done, seconds * 1000)
    job.stop = () => { clearTimeout(timer); done() }
  })
  jobs.set(root, job)
  useAnswerErrors.setState({ [root]: undefined })
  void (async () => {
    let failures = 0
    for (let attempt = 0; here() && attempt < 360; attempt++) {
      try {
        const { session, status } = await call('board.answers', { root })
        if (!here()) return
        if (session.id !== id || session.root !== root) return finish('Check your access to this thread.')
        failures = 0
        queryClient.setQueryData(['board', 'session', root], session)
        if (status === 'disabled') return finish("Cloud history is off. Nexus can't load this answer.")
        if (status !== 'waiting' || !session.pending) void refresh('thread', root)
        if (!session.pending) return finish()
        await wait(status === 'more' ? 0 : attempt < 20 ? 2 : 5)
      } catch {
        if (!here() || ++failures >= 4) break
        await wait(2 ** failures)
      }
    }
    finish("Couldn't load the answer. Retry to check without resending.")
  })()
}
