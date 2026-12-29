import { chosenPalette } from './chosenPalette'
import { Moon, Sun } from 'lucide-react'
import { isDefaultInterface } from '@/models/defaultInterface'
import { defineCommand } from '@/models/registry'
import { setTheme } from '@/models/settings'
defineCommand({ id: 'theme.light', label: 'Use the light theme', icon: Sun, group: 'Window', run: () => setTheme('light') })
defineCommand({ id: 'theme.dark', label: 'Use the dark theme', icon: Moon, group: 'Window', run: () => setTheme('dark') })
defineCommand({ id: 'theme.system', label: "Follow the computer's theme", group: 'Window', run: () => setTheme('system') })

// A new window or a switch of account can restore the colors without asking the server at startup.
chosenPalette.subscribe(({ current }, previous) => {
  if (current !== previous.current) void import('./palette').then(({ apply }) => apply(chosenPalette.getState().current)).catch(() => {})
})

// The worn theme's layout over the person's own arrangement, and its page as the shared rules say (themeLayout.ts).
// A default-interface window wears none of it.
chosenPalette.subscribe(({ current }, previous) => {
  // The same theme read again changes nothing, and a notice the person closed stays closed.
  if (isDefaultInterface() || JSON.stringify(current) === JSON.stringify(previous.current)) return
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
