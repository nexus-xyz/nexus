import { FileDiff } from 'lucide-react'
import { useNavigation } from '@/models/navigation'
import { toggleTool } from '@/models/pane'
import type { FileDiff as Diff } from '@shared/nexus-kit/protocol/types'
import { defineCommand, defineOverlay, defineSlot, defineTool, part } from '@/models/registry'
import { sessionOf } from '@/models/sessions'
import { CommentChips } from './components/CommentChips'

declare module '@/models/registry' {
  interface Overlays {
    /** `part`: one hunk of the diff. `back`: what it goes back to, such as `at the last commit`. */
    discard: { session: string; diff: Diff; part?: number; back: string }
    'merge-back': { session: string }
  }
}

defineOverlay({ id: 'discard', component: part(() => import('./components/Discard').then((m) => m.Discard)) })
defineOverlay({ id: 'merge-back', component: part(() => import('./components/MergeBack').then((m) => m.MergeBack)) })

const open = () => sessionOf(useNavigation.getState().route)

defineTool({ id: 'changes', label: 'Changes', icon: FileDiff, order: 10, component: part(() => import('./components/Changes').then((m) => m.Changes)) })
defineSlot({ slot: 'session.tray', id: 'changes.comments', order: 90, component: CommentChips })
defineCommand({ id: 'changes.toggle', label: 'Show changes', icon: FileDiff, keys: 'Mod+Shift+D', group: 'Session', when: () => !!open(), run: () => toggleTool(open()!, 'changes') })
