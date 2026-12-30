import type { ReactNode } from 'react'

/** A notice at the foot of the window: it covers little and takes no focus. */
export function Card({ title, children, actions }: { title: string; children?: ReactNode; actions: ReactNode }) {
  return (
    <section aria-label={title} className="animate-pop pointer-events-auto w-full max-w-120 rounded-lg bg-lid p-4 shadow-pop ring-1 ring-ring-menu">
      <h2 className="text-sm font-semibold">{title}</h2>
      {children && <div className="selectable -mx-1 mt-1 -mb-1 max-h-40 scroll-py-1 overflow-y-auto px-1 pb-1 text-sm text-muted-foreground">{children}</div>}
      <div className="mt-3 flex flex-wrap justify-end gap-2">{actions}</div>
    </section>
  )
}
