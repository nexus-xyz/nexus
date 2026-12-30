import { Suspense } from 'react'
import { useStashed } from '@/models/drafts'
import { part } from '@/models/registry'
import type { StashList as ListView } from './StashList'

export interface StashProps {
  draft: string
  open: boolean
  onOpenChange(open: boolean): void
}

/** Few people park a draft: the list loads when there is one. */
const StashList = part<Parameters<typeof ListView>[0]>(() => import('./StashList').then((m) => m.StashList))

export function Stash(props: StashProps) {
  const drafts = useStashed()
  if (drafts.length === 0) return null
  return (
    <Suspense>
      <StashList {...props} drafts={drafts} />
    </Suspense>
  )
}
