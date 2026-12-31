import { chosenPalette, nexusColours } from './chosenPalette'
import { forgetMode, wearSavedMode } from './modes'
import { Moon, RotateCcw, Sun, Upload } from 'lucide-react'
import { restoreBackground, wearThemeBackground } from '@/features/backgrounds'
import { defaultInterface, leaveDefaultInterface, onRestore, restoreDefaultInterface } from '@/models/interface'
import { notify } from '@/models/notices'
import { defineCommand, defineOverlay, part } from '@/models/registry'
import { openOverlay } from '@/models/overlay'
import { setTheme } from '@/models/settings'

declare module '@/models/registry' {
  interface Overlays {
    /** Publishes what is on screen to the catalog: colours, layout and the pixel scene behind the app. */
    'publish-theme': object
  }
}
// What publishing needs (the scene's pictures, the preview) loads with the dialog only.
defineOverlay({ id: 'publish-theme', component: part(() => import('./publish/PublishTheme').then((m) => m.PublishTheme)) })
defineCommand({ id: 'theme.publish', label: 'Publish current theme', icon: Upload, group: 'Window', run: () => openOverlay('publish-theme') })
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

// The worn theme's background, for New session (features/backgrounds). A default-interface window draws none.
const tellBackground = () => wearThemeBackground(defaultInterface ? undefined : chosenPalette.getState().current?.background)
tellBackground()
chosenPalette.subscribe(({ current }, previous) => current !== previous.current && tellBackground())

// The worn theme's layout over the person's own arrangement, and its page as the shared rules say (themeLayout.ts).
// A default-interface window wears none of it.
chosenPalette.subscribe(({ current }, previous) => {
  // The same theme read again changes nothing, and a notice the person closed stays closed.
  if (defaultInterface || JSON.stringify(current) === JSON.stringify(previous.current)) return
  // Read when needed: it brings the Browser and the sessions, which the first draw does not need.
  void import('./themeLayout')
    .then(({ offerPage, wearLayout }) => {
      // A later theme came meanwhile: that one's turn.
      if (chosenPalette.getState().current !== current) return
      wearLayout(current)
      offerPage(current)
    })
    .catch(() => {})
})

if (defaultInterface)
  notify('Default interface', {
    description: "Nexus doesn't use your colors, layout or background until you reopen it normally. Nothing was deleted.",
    stays: true,
    action: { label: 'Reopen normally', run: leaveDefaultInterface },
  })
