import { kept } from '@/models/kept'
import type { SidebarRow } from '@shared/view-models'

const useFolds = kept<readonly string[]>('folds', { was: { open: 'sidebar.folds' } })

/** Whether a fold of the sidebar is open. Another window shows the same, and so does the next start. */
export function useFold(key: string): [boolean, () => void] {
  const open = useFolds((all) => !!all.open?.includes(key))
  return [
    open,
    () => {
      const now = useFolds.getState().open ?? []
      useFolds.put('open', now.includes(key) ? now.filter((one) => one !== key) : [...now, key])
    },
  ]
}

/** A reply or a limit not seen yet. */
export const isNews = ({ mark, state }: SidebarRow) => mark === 'you' && (state === 'Finished, unread' || state === 'Limited')
/** It waits on the person's answer. */
export const asksYou = (row: SidebarRow) => row.mark === 'you' && !isNews(row)
