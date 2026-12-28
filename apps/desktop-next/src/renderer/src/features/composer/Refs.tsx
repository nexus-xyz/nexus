import { FileText, X } from 'lucide-react'
import type { Ref } from '@/lib/artifactRefs'
import { Icon, IconButton } from '@/ui'

/** The artifacts a message refers to, each with its name. `remove` takes one out; without it they are only shown. */
export function Refs({ refs, remove }: { refs: readonly Ref[]; remove?(ref: Ref): void }) {
  return (
    <ul aria-label="Referenced artifacts" className="flex flex-wrap gap-1.5">
      {refs.map((one) => (
        <li key={one.id} className="flex h-8 max-w-64 items-center gap-1.5 rounded-control bg-well pr-1 pl-2.5 text-sm text-foreground">
          <Icon icon={FileText} size={14} className="shrink-0 text-icon" />
          <span className="min-w-0 fade-end">{one.title}</span>
          <span className="shrink-0 pr-1.5 text-xs text-faint">{one.version}</span>
          {remove && <IconButton icon={X} label={`Remove ${one.title}`} size="sm" onClick={() => remove(one)} />}
        </li>
      ))}
    </ul>
  )
}
