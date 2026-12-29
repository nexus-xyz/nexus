import { defineSettingsSection, part } from '@/models/registry'
import { platform } from '@/services/platform'

defineSettingsSection({
  id: 'remote-control',
  label: 'Remote control',
  row: 'computer',
  order: 20,
  visible: () => platform().has.localEngine,
  words: 'phone mobile control from my phone remote access devices pair connect',
  rows: [
    { anchor: 'remote-control', label: 'Remote control', words: 'phone control turn on off enable mobile' },
    { anchor: 'remote-awake', label: 'Keep this computer awake while Remote control is on', words: 'sleep awake plugged in' },
    { anchor: 'same-network', label: 'Faster on the same network', words: 'direct wifi local network lan relay' },
    { anchor: 'remote-devices', label: 'Devices that can control this computer', words: 'phones allow remove approve trusted devices' },
  ],
  component: part(() => import('./RemoteControl').then((m) => m.RemoteControl)),
})
