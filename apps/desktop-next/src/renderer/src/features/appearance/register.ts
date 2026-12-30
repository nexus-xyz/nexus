import { chosenPalette, nexusColours } from './chosenPalette'
import { forgetMode, wearSavedMode } from './modes'
import { Moon, RotateCcw, Sun } from 'lucide-react'
import { restoreBackground } from '@/features/backgrounds'
import { defaultInterface, leaveDefaultInterface, onRestore, restoreDefaultInterface } from '@/models/interface'
import { notify } from '@/models/notices'
import { defineCommand } from '@/models/registry'
import { setTheme } from '@/models/settings'

defineCommand({ id: 'theme.light', label: 'Use the light theme', icon: Sun, group: 'Window', run: () => setTheme('light') })
defineCommand({ id: 'theme.dark', label: 'Use the dark theme', icon: Moon, group: 'Window', run: () => setTheme('dark') })
defineCommand({ id: 'theme.system', label: "Follow the computer's theme", group: 'Window', run: () => setTheme('system') })
// Fixed: no layout hides it (docs/ARRANGEMENT.md). It restores every open window, as the app menu does (models/interface.ts).
defineCommand({ id: 'interface.restore', label: 'Restore default interface', icon: RotateCcw, group: 'Window', fixed: true, run: restoreDefaultInterface })

// The account keeps its themes: this device wears the Nexus colors until the person chooses again (Colours.tsx).
onRestore(() => {
  nexusColours.put('on', true)
  chosenPalette.put('current', undefined)
})
onRestore(restoreBackground)
onRestore(forgetMode)
wearSavedMode()

// A new window or a switch of account can restore the colors without asking the server at startup.
chosenPalette.subscribe(({ current }, previous) => {
  if (current !== previous.current && !defaultInterface) void import('./palette').then(({ apply }) => apply(chosenPalette.getState().current)).catch(() => {})
})

if (defaultInterface)
  notify('Default interface', {
    description: "Nexus doesn't use your colors, layout or background until you reopen it normally. Nothing was deleted.",
    stays: true,
    action: { label: 'Reopen normally', run: leaveDefaultInterface },
  })
