import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({
  id: 'developer', label: 'Developer apps', row: 'advanced', order: 70, account: true,
  under: 'Register a Nexus app and manage client IDs', words: 'developer client id fork oauth revoke',
  component: part(() => import('./Developer').then((m) => m.Developer)),
})
