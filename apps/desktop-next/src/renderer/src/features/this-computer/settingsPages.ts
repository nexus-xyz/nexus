import { useDesktop } from '@/models/desktop'
import { defineSettingsSection, part } from '@/models/registry'
import { platform } from '@/services/platform'

defineSettingsSection({
  id: 'computer',
  label: 'This computer',
  row: 'computer',
  visible: () => platform().has.desktop,
  useSign: () => (useDesktop((s) => s.state?.update.phase === 'ready' || s.state?.update.phase === 'available') ? 'Update ready' : undefined),
  words: 'app desktop',
  rows: [
    { anchor: 'updates', label: 'Updates', words: 'version check new release restart notes' },
    { anchor: 'update-channel', label: 'Update channel', words: 'beta stable early preview' },
    { anchor: 'awake', label: 'Keep this computer awake', words: 'keep awake sleep idle hold caffeine while agents work' },
    { anchor: 'display', label: 'Keep the display on', words: 'screen monitor sleep turn off' },
    { anchor: 'login', label: 'Open at login', words: 'startup autostart automatically when computer starts' },
    { anchor: 'hidden', label: 'Start in the tray', words: 'menu bar hidden minimized background without window' },
    { anchor: 'keep-agents', label: 'Keep agents running when Nexus quits', words: 'background service close quit exit' },
    { anchor: 'follow-edits', label: "Follow the agent's edits", words: 'changes pane' },
    { anchor: 'vim', label: 'Vim mode', words: 'ide editor keys' },
    { anchor: 'servers', label: 'Open the browser when the agent starts a server', words: 'localhost preview' },
    { anchor: 'co-author', label: 'Credit Nexus as co-author', words: 'git commit trailer co-authored-by attribution signature' },
    { anchor: 'websites', label: 'Clear website data', words: 'cookies cache history built in browser sign out' },
    { anchor: 'links', label: 'Open Nexus links', words: 'nexus:// protocol default app' },
    { anchor: 'files', label: 'Settings file', words: 'settings.json config folder finder edit raw' },
  ],
  component: part(() => import('./ThisComputer').then((m) => m.ThisComputer)),
})
