import { defineSettingsSection, part } from '@/models/registry'
import { MEMORY, PERMISSIONS, PERSONALITY, usePausedSign } from './parts'

defineSettingsSection({
  id: 'assistant',
  label: 'Permissions',
  row: 'approvals',
  order: 1,
  account: true,
  words: 'nexus assistant agent approvals privacy trust alerts watches',
  rows: PERMISSIONS,
  useSign: usePausedSign,
  component: part(() => import('./Assistant').then((m) => m.Permissions)),
})
defineSettingsSection({
  id: 'memory',
  label: 'Memory',
  row: 'approvals',
  order: 2,
  account: true,
  words: 'nexus assistant agent notes',
  rows: MEMORY,
  component: part(() => import('./Memory').then((m) => m.Memory)),
})
defineSettingsSection({
  id: 'personality',
  label: 'Personality',
  row: 'approvals',
  order: 3,
  account: true,
  words: 'nexus assistant agent name voice',
  rows: PERSONALITY,
  component: part(() => import('./Personality').then((m) => m.Personality)),
})
