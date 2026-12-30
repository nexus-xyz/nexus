import { Shield } from 'lucide-react'
import { type KeyboardEvent, type MouseEvent, useState } from 'react'
import { cn } from '@/lib/cn'
import { Button, Icon } from '@/ui'
import { mayAllow, mayClick } from '../approval'

export function TrustQuestion({ name, turnsOn, error, onAnswer, className }: { name: string; turnsOn: string; error?: string; onAnswer(trusted: boolean): void; className?: string }) {
  const [since] = useState(() => performance.now())
  // The same rules as for allowing a request: a click that was on its way, a second click and a held key allow nothing.
  const allowing = {
    onKeyDown: (event: KeyboardEvent) => {
      if ((event.key === 'Enter' || event.key === ' ') && !mayAllow({ since, whole: true }, undefined, event.repeat)) event.preventDefault()
    },
    onClick: (event: MouseEvent) => {
      if (mayClick(since) && (event.detail === 1 || mayAllow({ since, whole: true }))) onAnswer(true)
    },
  }
  return (
    <section role="group" aria-label={`Trust this project's ${name} settings?`} className={cn('flex flex-col gap-2 text-sm', className)}>
      <h2 className="flex items-center gap-2 font-medium text-foreground">
        <Icon icon={Shield} size={14} className="text-waiting" />
        Trust this project's {name} settings?
      </h2>
      <p className="text-muted-foreground">
        Trusting this project turns on {turnsOn}. Until then, {name} uses only your own settings here. To change this later, open the project's menu in the sidebar and choose Trust and memory.
      </p>
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      <div className="flex flex-wrap justify-end gap-2">
        <Button onClick={() => onAnswer(false)}>Keep off</Button>
        <Button {...allowing}>Trust project</Button>
      </div>
    </section>
  )
}
