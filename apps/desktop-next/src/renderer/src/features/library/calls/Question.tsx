import type { ReactNode } from 'react'
import { Button } from '@/ui'
import type { Permission } from './answers'

/** A question about the page, over its lower edge. The page stays in use until somebody answers. */
export const PageQuestion = ({ label, children, actions }: { label: string; children: ReactNode; actions: ReactNode }) => (
  <div role="alertdialog" aria-label={label} className="absolute inset-x-3 bottom-3 z-20 mx-auto flex w-fit max-w-full animate-arrive flex-wrap items-center justify-end gap-2 rounded-md bg-lid py-2 pr-2 pl-3 text-sm shadow-pop ring-1 ring-ring-menu">
    <span className="min-w-0 flex-1 basis-60">{children}</span>
    <span className="flex shrink-0 gap-2">{actions}</span>
  </div>
)

const ASKS: Record<Permission, { label: string; words: string }> = {
  ai: { label: 'Let this artifact use AI?', words: 'This artifact wants to use AI. It counts as your usage.' },
  shared: { label: 'Let this artifact save shared data?', words: 'This artifact wants to save data that everyone who can open it sees.' },
}

export const PermissionQuestion = ({ what, onAnswer }: { what: Permission; onAnswer(yes: boolean): void }) => (
  <PageQuestion
    label={ASKS[what].label}
    actions={
      <>
        <Button size="sm" onClick={() => onAnswer(false)}>
          Don't allow
        </Button>
        <Button size="sm" variant="primary" onClick={() => onAnswer(true)}>
          Allow
        </Button>
      </>
    }
  >
    {ASKS[what].words}
  </PageQuestion>
)
