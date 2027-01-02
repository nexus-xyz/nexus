import { Lock } from 'lucide-react'
import { createContext, type ReactNode, useContext } from 'react'
import { Icon } from '@/ui'

/** Whether the person may only read this page: a member who isn't a project admin. */
export const ReadOnly = createContext(false)

/** The top of a project's page: its name, one sentence on what it does, and its main action. */
export function Head({ title, hint, action }: { title: string; hint: ReactNode; action?: ReactNode }) {
  const readOnly = useContext(ReadOnly)
  return (
    <div className="mb-6 flex flex-wrap items-start gap-x-4 gap-y-3">
      <div className="min-w-60 flex-1">
        <h2 className="text-lg font-semibold text-foreground">{title}</h2>
        <p className="mt-0.5 max-w-prose text-sm text-pretty text-muted-foreground">{hint}</p>
        {readOnly && (
          <p className="mt-1.5 flex items-center gap-1.5 text-xs text-muted-foreground">
            <Icon icon={Lock} size={12} />
            Only a project admin can change these.
          </p>
        )}
      </div>
      {action && <div className="flex shrink-0 flex-wrap items-center gap-2">{action}</div>}
    </div>
  )
}
