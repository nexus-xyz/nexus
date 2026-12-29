import { useDesktop } from '@/models/desktop'
import { defineSettingsSection, part } from '@/models/registry'
import { platform } from '@/services/platform'

defineSettingsSection({
  id: 'about',
  label: 'About and updates',
  row: 'about',
  visible: () => platform().has.desktop,
  useSign: () => (useDesktop((s) => s.state?.update.phase === 'ready' || s.state?.update.phase === 'available') ? 'Update ready' : undefined),
  words: 'software',
  rows: [
    { anchor: 'updates', label: 'Updates', words: 'version check new release restart notes software update' },
    { anchor: 'update-channel', label: 'Update channel', words: 'beta stable early preview' },
    { anchor: 'privacy-policy', label: 'Privacy policy', words: 'legal data' },
    { anchor: 'terms', label: 'Customer terms', words: 'legal agreement conditions' },
  ],
  component: part(() => import('./About').then((m) => m.About)),
})
