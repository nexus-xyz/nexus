import { Keyboard } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { defineCommand } from '@/models/registry'
import './commands'

defineCommand({ id: 'shortcuts.open', label: 'Keyboard shortcuts', icon: Keyboard, group: 'Window', run: () => navigate('settings', { section: 'shortcuts' }) })
