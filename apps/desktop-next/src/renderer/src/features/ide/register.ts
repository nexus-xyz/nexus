import { CodeXml, Keyboard, MessageSquarePlus, PanelRight } from 'lucide-react'
import { ADD_KEYS, ideShown, isIde, placeNow, toggleIde, toggleIdeSession } from '@/models/ide'
import { defineCommand, defineSlot } from '@/models/registry'
import { hasFiles } from '@/models/workbench/files'
import { isPhone, setVim, useSettings } from '@/models/settings'
import { IdeChip, SessionChip } from './Chips'

const group = 'Session'
defineSlot({ slot: 'session.header', id: 'ide', order: 800, component: IdeChip })
defineSlot({ slot: 'session.header', id: 'ide.session', order: 860, component: SessionChip })
defineCommand({
  id: 'ide.toggle',
  label: 'Open or close the editor',
  icon: CodeXml,
  group,
  when: () => {
    const place = placeNow()
    return place !== undefined && (isIde(place) || hasFiles(place))
  },
  run: () => toggleIde(placeNow()!),
})
defineCommand({ id: 'ide.session', label: 'Show or hide the session beside the editor', icon: PanelRight, group, when: () => ideShown() && !isPhone(), run: toggleIdeSession })
defineCommand({ id: 'ide.add-selection', label: 'Add the selection to the message', icon: MessageSquarePlus, keys: ADD_KEYS, group, when: () => placeNow() !== undefined, run: () => void import('@/models/workbench/selection').then(({ addSelection }) => addSelection(placeNow()!)) })
defineCommand({ id: 'ide.vim', label: "Toggle Vim mode in the editor", icon: Keyboard, group, run: () => setVim(!useSettings.getState().vim) })
