import { commands, defineSettingsSection, part } from '@/models/registry'
import { platform } from '@/services/platform'

defineSettingsSection({ id: 'shortcuts', label: 'Shortcuts', row: 'shortcuts', order: 12, words: 'keyboard keys bindings rebind hotkeys', rows: [{ anchor: 'shortcut', label: 'Global shortcut', words: 'ask nexus from anywhere system wide hotkey alt space quick ask', visible: () => platform().has.desktop }], finds: () => commands.all().filter(({ id, palette, keys }) => (keys || palette !== false) && !id.endsWith('.alias') && !/jump[2-9]$/.test(id)).map(({ id, label }) => ({ anchor: id, label, words: 'shortcut keys', minor: true })), component: part(() => import('./Shortcuts').then((m) => m.Shortcuts)) })
