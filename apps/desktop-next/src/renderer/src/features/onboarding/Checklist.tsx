import { X } from 'lucide-react'
import { useEffect } from 'react'
import { isConnected } from '@/features/plans'
import { useStanding } from '@/models/account'
import { lookAtAgents } from '@/models/agents'
import { usePlansView } from '@/models/cloudPlans'
import { useGithub } from '@/models/github'
import { navigate } from '@/models/navigation'
import { usePlans } from '@/models/plans'
import { setSetupLeft, useSettings } from '@/models/settings'
import { IconButton } from '@/ui'
import { joinedOf } from './sources'
import { goTo, stepsNow } from './state'
import { leftOf, type Step } from './steps'
import { useAccounts } from './useWork'

const ROWS: Record<Step, { label: string; open(): void }> = {
  plan: { label: 'Connect your subscriptions', open: () => navigate('settings', { section: 'agents' }) },
  github: { label: 'Connect GitHub', open: () => goTo('github') },
  work: { label: 'Connect your work', open: () => goTo('work') },
}

/** What the person put off in the first run. A row goes once its step is done, here or elsewhere, and not when it is opened. */
export function SetupChecklist() {
  const saved = useSettings((s) => s.setupLeft)
  // Which steps there are comes from who is here, and from what the server takes.
  useStanding()
  usePlansView()
  const done = useDone(saved)
  const kept = saved.filter((step) => !done.includes(step as Step))
  useEffect(() => {
    if (kept.length < saved.length) setSetupLeft(kept)
  })
  const left = leftOf(stepsNow(), saved, done)
  if (left.length === 0) return null
  return (
    <section aria-label="Finish setup" className="flex shrink-0 flex-col border-t border-border px-2 py-1">
      <div className="flex h-7 items-center gap-1.5 pl-2.5 text-xs text-faint">
        <span>Finish setup</span>
        <span className="flex-1">{left.length} left</span>
        <IconButton icon={X} label="Dismiss setup" size="sm" onClick={() => setSetupLeft([])} />
      </div>
      {left.map((step) => (
        <button key={step} type="button" className="transition-state h-row truncate rounded-control px-2.5 text-left text-sm text-foreground hover:bg-hover" onClick={ROWS[step].open}>
          {ROWS[step].label}
        </button>
      ))}
    </section>
  )
}

/** The steps that are known to be done. One that cannot be read now is not. */
function useDone(saved: readonly string[]): Step[] {
  const plan = saved.includes('plan')
  useEffect(() => {
    if (plan) lookAtAgents()
  }, [plan])
  const plans = usePlans()
  const { need } = useGithub(saved.includes('github'))
  const { data: accounts } = useAccounts(saved.includes('work') && stepsNow().includes('work'))
  const done: Record<Step, boolean> = {
    plan: !!plans?.some(isConnected),
    // `admin`: the rest is for an owner or admin.
    github: need === 'nothing' || need === 'admin',
    work: !!accounts && joinedOf(accounts).length > 0,
  }
  return (Object.keys(done) as Step[]).filter((step) => done[step])
}
