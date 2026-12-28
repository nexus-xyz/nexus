import { useAccount } from '@/models/account'
import { Moon, Sun } from 'lucide-react'
import { defineCommand } from '@/models/registry'
import { setTheme } from '@/models/settings'

defineCommand({ id: 'theme.light', label: 'Use the light theme', icon: Sun, group: 'Window', run: () => setTheme('light') })
defineCommand({ id: 'theme.dark', label: 'Use the dark theme', icon: Moon, group: 'Window', run: () => setTheme('dark') })
defineCommand({ id: 'theme.system', label: "Follow the computer's theme", group: 'Window', run: () => setTheme('system') })

useAccount.subscribe((now, before) => {
  if (now.auth !== before.auth) void import('./palette').then((module) => module.sync()).catch(() => {})
})
