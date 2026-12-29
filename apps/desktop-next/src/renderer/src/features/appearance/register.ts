import { chosenPalette } from './chosenPalette'
import { Moon, Sun } from 'lucide-react'
import { defineCommand } from '@/models/registry'
import { setTheme } from '@/models/settings'
import { offerPage, wearLayout } from './themeLayout'

defineCommand({ id: 'theme.light', label: 'Use the light theme', icon: Sun, group: 'Window', run: () => setTheme('light') })
defineCommand({ id: 'theme.dark', label: 'Use the dark theme', icon: Moon, group: 'Window', run: () => setTheme('dark') })
defineCommand({ id: 'theme.system', label: "Follow the computer's theme", group: 'Window', run: () => setTheme('system') })

// A new window or a switch of account can restore the colors without asking the server at startup.
chosenPalette.subscribe(({ current }, previous) => {
  if (current !== previous.current) void import('./palette').then(({ apply }) => apply(chosenPalette.getState().current)).catch(() => {})
})

// The worn theme's layout over the person's own arrangement, and its page as the shared rules say (themeLayout.ts).
chosenPalette.subscribe(({ current }, previous) => {
  // The same theme read again changes nothing, and a notice the person closed stays closed.
  if (JSON.stringify(current) === JSON.stringify(previous.current)) return
  void wearLayout(current)
  void offerPage(current)
})
