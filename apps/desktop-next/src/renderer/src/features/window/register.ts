import { ArrowLeft, ArrowRight, ExternalLink, PanelLeft, ZoomIn, ZoomOut } from 'lucide-react'
import { ideShown, toggleIdeFiles } from '@/models/ide'
import { goBack, goForward, useNavigation } from '@/models/navigation'
import { defineCommand } from '@/models/registry'
import { isPhone, setZoom, toggleSidebar, zoomBy } from '@/models/settings'
import { call, platform } from '@/services/platform'

const group = 'Window'

// In the IDE the files are where the sidebar was.
defineCommand({ id: 'sidebar.toggle', label: 'Toggle sidebar', icon: PanelLeft, keys: 'Mod+B', group, run: () => (ideShown() && !isPhone() ? toggleIdeFiles() : toggleSidebar()) })
defineCommand({ id: 'nav.back', label: 'Back', icon: ArrowLeft, keys: 'Mod+[', group, when: () => useNavigation.getState().back.length > 0, run: goBack })
defineCommand({ id: 'nav.forward', label: 'Forward', icon: ArrowRight, keys: 'Mod+]', group, when: () => useNavigation.getState().forward.length > 0, run: goForward })
defineCommand({ id: 'zoom.in', label: 'Larger text', icon: ZoomIn, keys: 'Mod+=', group, run: () => zoomBy(1) })
defineCommand({ id: 'zoom.out', label: 'Smaller text', icon: ZoomOut, keys: 'Mod+-', group, run: () => zoomBy(-1) })
defineCommand({ id: 'zoom.reset', label: 'Normal text size', keys: 'Mod+0', group, run: () => setZoom(1) })
defineCommand({ id: 'window.new', label: 'New window', icon: ExternalLink, keys: 'Mod+Shift+N', group, when: () => platform().has.newWindow, run: () => void call('app.newWindow') })
