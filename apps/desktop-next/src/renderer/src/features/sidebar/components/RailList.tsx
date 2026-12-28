import type { ReactNode } from 'react'

/** A tab's list: its name, what stands at the end of the name, and rows that scroll. */
export function RailList({ title, actions, head, foot, children }: { title: string; actions?: ReactNode; head?: ReactNode; foot?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="mt-0.5 mb-1.5 flex h-8 shrink-0 items-center gap-1 pr-3 pl-4">
        <h2 className="min-w-0 flex-1 truncate text-title font-semibold">{title}</h2>
        {actions}
      </div>
      {head}
      <div className="scroll-y scroll-edges min-h-0 flex-1 px-2 pb-2 [--foot:8px]">{children}</div>
      {foot}
    </div>
  )
}
