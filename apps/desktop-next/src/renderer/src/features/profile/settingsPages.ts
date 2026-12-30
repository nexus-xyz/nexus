import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({
  id: 'profile', label: 'Public profile', row: 'account', order: 15, account: true,
  under: 'Your handle, photo and links', words: 'visibility activity title public profile published items installs submit mcp server catalog',
  component: part(() => import('./ProfilePage').then((m) => m.ProfilePage)),
})
