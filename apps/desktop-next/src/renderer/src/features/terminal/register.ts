import { Columns2, PanelBottom, SquareTerminal } from 'lucide-react'
import { focusComposer, focusEditor, isIde, placeNow, setIdeSizes } from '@/models/ide'
import { failed } from '@/models/notices'
import { defineCommand, defineSlot } from '@/models/registry'
import { hidePanel, maximizePanel, panelOf, resetPanel, showPanel, togglePanel } from '@/models/workbench/panel'
import { hasTerminals, newGroup, splitShown } from '@/models/workbench/terminals'
import { PanelButton } from './PanelButton'

const has = () => {
  const place = placeNow()
  return place !== undefined && hasTerminals(place)
}
const group = 'Session'

defineSlot({ slot: 'session.header', id: 'terminal', order: 850, component: PanelButton })
defineSlot({ slot: 'bot.header', id: 'terminal.bot', order: 850, component: PanelButton })
defineCommand({
  id: 'terminal.toggle',
  label: 'Show or hide the terminal',
  icon: SquareTerminal,
  keys: 'Ctrl+`',
  group,
  when: has,
  run: () => {
    const place = placeNow()!
    if (panelOf(place).show === 'hidden') return togglePanel(place)
    hidePanel(place)
    // The cursor was in a shell that is gone from the screen.
    if (isIde(place)) focusEditor()
    else focusComposer()
  },
})
defineCommand({ id: 'terminal.maximize', label: 'Maximize or restore the terminal', icon: SquareTerminal, keys: 'Ctrl+Shift+~', group, when: has, run: () => maximizePanel(placeNow()!) })
defineCommand({
  id: 'terminal.new',
  label: 'New terminal',
  icon: SquareTerminal,
  group,
  when: has,
  run: () => {
    const place = placeNow()!
    showPanel(place)
    newGroup(place).catch(failed("The terminal didn't start"))
  },
})
defineCommand({
  id: 'terminal.split',
  label: 'Split the terminal',
  icon: Columns2,
  keys: 'Ctrl+Shift+5',
  group,
  when: () => has() && panelOf(placeNow()!).show !== 'hidden',
  run: () => void splitShown(placeNow()!)?.catch(failed("The terminal didn't start")),
})
defineCommand({
  id: 'layout.reset',
  label: 'Reset layout',
  icon: PanelBottom,
  group: 'Window',
  when: () => placeNow() !== undefined,
  run: () => {
    resetPanel(placeNow()!, true)
    setIdeSizes({ session: true, files: true, width: undefined, filesWidth: undefined })
  },
})
