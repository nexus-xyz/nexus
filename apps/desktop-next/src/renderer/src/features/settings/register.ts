import { Settings } from 'lucide-react'
import { defineRoute, navigate } from '@/models/navigation'
import { defineCommand, defineMenuItem, defineOverlay, loadPart, part, settingsPages, settingsSections } from '@/models/registry'
import type { Ask } from './parts'

declare module '@/models/navigation/route' {
  interface Routes {
    settings: { section?: string; row?: string }
  }
}
declare module '@/models/registry' {
  interface Overlays {
    confirm: { ask: Ask }
  }
}
const OWN = ['appearance', 'shortcuts', 'computer', 'notifications', 'about']
defineOverlay({ id: 'confirm', component: part(() => import('./Confirm').then((m) => m.Confirm)) })
defineRoute({ id: 'settings', path: '/settings', title: 'Settings', restore: false, anywhere: ({ section }) => ({ section }), component: part(async () => {
  // What this computer keeps needs nobody's answer, so its pages come with the view, and are in its first frame.
  const [{ Settings }] = await Promise.all([import('./Settings'), settingsPages().then(() => Promise.all(OWN.map((id) => loadPart(settingsSections.get(id)?.component))))])
  return Settings
}), list: part(() => Promise.all([import('./SettingsNav'), settingsPages()]).then(([m]) => m.SettingsNav)) })
defineCommand({ id: 'settings.open', label: 'Settings', icon: Settings, keys: 'Mod+,', group: 'Window', fixed: true, run: () => navigate('settings') })
defineMenuItem({ id: 'person.settings', menu: 'person', label: 'Settings', icon: Settings, keys: 'Mod+,', order: 10, run: () => navigate('settings') })
