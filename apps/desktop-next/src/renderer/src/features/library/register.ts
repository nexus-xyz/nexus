import { FileText } from 'lucide-react'
import { defineRoute, navigate } from '@/models/navigation'
import { defineCommand, defineOverlay, defineRailTab, defineSlot, part } from '@/models/registry'
import { DueAnswers } from './DueAnswers'

declare module '@/models/navigation/route' {
  interface Routes {
    library: { tab?: string; open?: string; v?: string; edit?: string }
  }
}

declare module '@/models/registry' {
  interface Overlays {
    /** `notes`: what of the file the sheet won't have. */
    'import-sheet': { name: string; notes: readonly string[]; make(): Promise<void> }
    /** The live data of the page `id`. */
    'page-data': { id: string; title: string }
  }
}

defineOverlay({ id: 'import-sheet', component: part(() => import('./sheet-files/ImportSheet').then((m) => m.ImportSheet)) })
defineOverlay({ id: 'page-data', component: part(() => import('./data/PageData').then((m) => m.PageData)) })
defineRoute({ id: 'library', path: '/library', title: 'Artifacts', needs: 'artifacts', component: part(() => import('./Library').then((m) => m.LibraryPage)) })
defineRailTab({ id: 'artifacts', label: 'Artifacts', icon: FileText, order: 40, account: true, routes: ['library'], list: part(() => import('./LibraryList').then((m) => m.LibraryList)), open: () => navigate('library', {}) })
defineSlot({ slot: 'session.header', id: 'library.answers', order: 0, fixed: true, component: DueAnswers })
defineCommand({
  id: 'library.open',
  label: 'Open Artifacts',
  icon: FileText,
  keys: 'Mod+Shift+A',
  group: 'Go to',
  run: () => navigate('library', {}),
})
