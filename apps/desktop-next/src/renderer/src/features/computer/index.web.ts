// For the website: of this page only what is the person's own at Nexus. The rest is about this computer.
import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({
  id: 'privacy',
  label: 'Privacy',
  row: 'privacy',
  order: 10,
  words: 'devices online status',
  rows: [
    { anchor: 'show-online', label: "Show when I'm online", words: 'presence online status team' },
    { anchor: 'error-reports', label: 'Send crash and error reports', words: 'diagnostics telemetry bugs crashes sentry privacy' },
  ],
  component: part(() => import('./Privacy').then((m) => m.Privacy)),
})
