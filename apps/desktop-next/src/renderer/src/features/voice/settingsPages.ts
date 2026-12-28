import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({
  id: 'voice',
  label: 'Voice',
  row: 'voice',
  order: 10,
  words: 'talk speak call microphone',
  rows: [
    { anchor: 'voice-notes', label: 'Spoken progress updates', words: 'voice call' },
    { anchor: 'voice-cards', label: 'Answer requests by voice', words: 'voice call approvals questions' },
  ],
  component: part(() => import('./VoiceRows').then((m) => m.VoiceRows)),
})
