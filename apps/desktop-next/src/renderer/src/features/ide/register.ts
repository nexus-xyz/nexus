import { CodeXml, Keyboard, MessageSquarePlus, PanelRight } from 'lucide-react'
import { ADD_KEYS, botOf, ideShown, isIde, placeNow, toggleIde, toggleIdeSession } from '@/models/ide'
import { useNavigation } from '@/models/navigation'
import { defineCommand, defineSlot } from '@/models/registry'
import { hasFiles } from '@/models/workbench/files'
import { isPhone, setVim, useSettings } from '@/models/settings'
import { IdeChip, SessionChip } from './Chips'

const group = 'Session'
/** The editor takes a session's page. A bot's page keeps its own, with the pane beside it. */
const editorPlace = () => (botOf(useNavigation.getState().route) === undefined ? placeNow() : undefined)
defineSlot({ slot: 'session.header', id: 'ide', order: 800, component: IdeChip })
defineSlot({ slot: 'session.header', id: 'ide.session', order: 860, component: SessionChip })
defineCommand({
  id: 'ide.toggle',
  label: 'Open or close the editor',
  icon: CodeXml,
  group,
  when: () => {
    const place = editorPlace()
    return place !== undefined && (isIde(place) || hasFiles(place))
  },
  run: () => toggleIde(editorPlace()!),
})
defineCommand({ id: 'ide.session', label: 'Show or hide the session beside the editor', icon: PanelRight, group, when: () => ideShown() && !isPhone(), run: toggleIdeSession })
defineCommand({ id: 'ide.add-selection', label: 'Add the selection to the message', icon: MessageSquarePlus, keys: ADD_KEYS, group, when: () => editorPlace() !== undefined, run: () => void import('@/models/workbench/selection').then(({ addSelection }) => addSelection(editorPlace()!)) })
defineCommand({ id: 'ide.vim', label: "Toggle Vim mode in the editor", icon: Keyboard, group, run: () => setVim(!useSettings.getState().vim) })
