import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({ id: 'instructions', label: 'Instructions', row: 'instructions', account: true, words: 'CLAUDE.md AGENTS.md custom system prompt rules personality preferences tone about me every agent', component: part(() => import('./Instructions').then((m) => m.Instructions)) })
