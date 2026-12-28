import { X } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { addProject, useLists } from '@/models/sessions'
import { setSetupLeft, useSettings } from '@/models/settings'
import { call, platform } from '@/services/platform'
import { IconButton } from '@/ui'
import { goTo } from './state'

const ROWS: Record<string, { label: string; open(): void }> = {
  plan: { label: 'Connect your subscriptions', open: () => navigate('settings', { section: 'agents' }) },
  github: { label: 'Connect GitHub', open: () => goTo('github') },
  project: {
    label: 'Open a project',
    open: () => void call('app.pickFolder').then((folder) => folder && addProject(folder)),
  },
}

/** What the person put off in the first run. A row goes once its step was opened, or done elsewhere. */
export function SetupChecklist() {
  const saved = useSettings((s) => s.setupLeft)
  const hasProject = useLists((s) => s.projects.some(({ server }) => server === 'local'))
  const left = saved.filter((step) => ROWS[step] && !(step === 'project' && (hasProject || !platform().has.folderPicker)))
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
            // A project is done when there is one; the others once their page was opened.
            if (step !== 'project') done(step)
          }}
        >
          {ROWS[step]!.label}
        </button>
      ))}
    </section>
  )
}
