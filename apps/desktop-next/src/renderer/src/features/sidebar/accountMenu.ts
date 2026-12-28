import { openOverlay } from '@/models/overlay'
import { railShown } from '@/models/settings'
import { scopedStore } from '@/models/scope'

/** The menu on the person's picture, so that its shortcut can open it. */
export const useAccountMenu = scopedStore(() => ({ open: false }))

/** The switch-account key: the menu on the picture, or where the rail is out of sight, the palette's list of accounts. */
export function switchAccount() {
  if (railShown()) useAccountMenu.setState((s) => ({ open: !s.open }))
  else openOverlay('palette', { query: '@' })
}
