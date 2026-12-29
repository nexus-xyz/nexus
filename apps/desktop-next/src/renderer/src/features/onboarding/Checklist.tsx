import { X } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { setSetupLeft, useSettings } from '@/models/settings'
import { IconButton } from '@/ui'
import { goTo } from './state'

const ROWS: Record<string, { label: string; open(): void }> = {
  plan: { label: 'Connect your subscriptions', open: () => navigate('settings', { section: 'agents' }) },
  github: { label: 'Connect GitHub', open: () => goTo('github') },
  work: { label: 'Connect your work', open: () => goTo('work') },
}

/** What the person put off in the first run. A row goes once its step was opened. */
export function SetupChecklist() {
  const saved = useSettings((s) => s.setupLeft)
  const left = saved.filter((step) => ROWS[step])
  if (left.length === 0) return null
  const done = (step: string) => setSetupLeft(saved.filter((one) => one !== step))
  return (
    <section aria-label="Finish setup" className="flex shrink-0 flex-col border-t border-border px-2 py-1">
      <div className="flex h-7 items-center gap-1.5 pl-2.5 text-xs text-faint">
        <span>Finish setup</span>
        <span className="flex-1">{left.length} left</span>
        <IconButton icon={X} label="Dismiss setup" size="sm" onClick={() => setSetupLeft([])} />
      </div>
      {left.map((step) => (
        <button
          key={step}
          type="button"
          className="transition-state h-row truncate rounded-control px-2.5 text-left text-sm text-foreground hover:bg-hover"
          onClick={() => {
            ROWS[step]!.open()
            done(step)
          }}
        >
          {ROWS[step]!.label}
        </button>
      ))}
    </section>
  )
}
