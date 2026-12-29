import { Search } from 'lucide-react'
import { toggleOverlay } from '@/models/overlay'
import { defineCommand, defineOverlay } from '@/models/registry'
import { Search as Palette } from './Search'

declare module '@/models/registry' {
  interface Overlays {
    /** `query`: what the field starts with. `@` lists the accounts. */
    palette: { query?: string }
  }
}
// Not a `part`: what the person types right after the shortcut must land in it (Search.tsx).
defineOverlay({ id: 'palette', component: Palette })
defineCommand({ id: 'palette.open', label: 'Search', icon: Search, keys: 'Mod+K', palette: false, fixed: true, run: () => toggleOverlay('palette') })
