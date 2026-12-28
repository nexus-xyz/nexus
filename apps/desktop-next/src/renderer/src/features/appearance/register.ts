import { chosenPalette } from './chosenPalette'
import { Moon, Sun } from 'lucide-react'
import { defineCommand } from '@/models/registry'
import { setTheme } from '@/models/settings'

defineCommand({ id: 'theme.light', label: 'Use the light theme', icon: Sun, group: 'Window', run: () => setTheme('light') })
defineCommand({ id: 'theme.dark', label: 'Use the dark theme', icon: Moon, group: 'Window', run: () => setTheme('dark') })
defineCommand({ id: 'theme.system', label: "Follow the computer's theme", group: 'Window', run: () => setTheme('system') })

// A new window or a switch of account can restore the colors without asking the server at startup.
chosenPalette.subscribe(({ current }, previous) => {
  if (current !== previous.current) void import('./palette').then(({ apply }) => apply(chosenPalette.getState().current)).catch(() => {})
})
