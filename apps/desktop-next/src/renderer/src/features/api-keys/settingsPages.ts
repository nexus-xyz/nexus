import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({
  id: 'api-keys',
  label: 'API keys',
  row: 'advanced',
  order: 60,
  under: 'For scripts and tools that call Nexus',
  account: true,
  words: 'token developer script',
  rows: [
    { anchor: 'new-key', label: 'Create an API key', words: 'new token secret ci script' },
    { anchor: 'keys', label: 'Your API keys', words: 'revoke delete token list' },
    { anchor: 'api', label: 'For developers', words: 'api reference documentation oauth client id' },
    { anchor: 'apps', label: 'Signed-in apps', words: 'sessions devices cli log out everywhere revoke' },
  ],
  component: part(() => import('./ApiKeys').then((m) => m.ApiKeys)),
})
