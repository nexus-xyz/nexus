import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({
  id: 'agent-actions',
  label: 'App actions',
  row: 'approvals',
  order: 1.5,
  account: true,
  // Only where Gateway relays what agents do in the app.
  visible: (access) => !!access.features.actionRelay,
  words: 'what agents may do in the app bots cloud sessions archive pin rename snooze',
  rows: [
    { anchor: 'bots', label: 'What bots may do in the app', words: 'bot archive restore pin rename snooze stop mark read project window open own team sessions' },
    { anchor: 'cloud-sessions', label: 'What cloud sessions may do in the app', words: 'cloud session archive restore pin rename snooze stop mark read project window open own team sessions' },
  ],
  component: part(() => import('./AgentActions').then((m) => m.AgentActions)),
})
