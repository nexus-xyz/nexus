import { defineSettingsSection, part } from '@/models/registry'
import { platform } from '@/services/platform'

defineSettingsSection({
  id: 'shared-memory',
  label: 'Shared memory',
  row: 'approvals',
  order: 3,
  visible: () => platform().has.localEngine,
  words: 'notes agents share remember claude codex this computer',
  rows: [
    { anchor: 'share', label: 'Share memory between agents', words: 'turn on off shared memory notes local coding agents sessions' },
    { anchor: 'shared-notes', label: 'Shared notes', words: 'agents remember add edit move copy delete forget note repository' },
    { anchor: 'exchange', label: 'Import and export shared notes', words: 'claude code codex memory.md markdown file backup copy' },
    { anchor: 'project-memory', label: 'Memory for each project', words: 'this repository only off shared project' },
  ],
  component: part(() => import('./SharedMemory').then((m) => m.SharedMemory)),
})
