import { useWeb } from '@/features/settings'
import { navigate } from '@/models/navigation'
import type { Target } from './items'

/** Opens what a notification leads to. */
export function useGo() {
  const web = useWeb()
  return (to: Target) => {
    if ('settings' in to) navigate('settings', { section: to.settings, ...(to.row && { row: to.row }) })
    else if ('artifact' in to) navigate('library', { open: to.artifact })
    else if ('site' in to) web.openSite(to.site)
    else if ('meeting' in to) navigate('meeting', to)
    else web.open(to.web)
  }
}
