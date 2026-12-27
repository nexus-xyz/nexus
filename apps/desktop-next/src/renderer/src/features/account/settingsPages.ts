import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({ id: 'account', label: 'Account', row: 'account', order: 10, words: 'organization sign out email name gateway role', rows: [{ anchor: 'organization', label: 'Organization', words: 'switch change company workspace team' }, { anchor: 'gateway', label: 'Nexus server', words: 'gateway address url' }, { anchor: 'sign-in-methods', label: 'Sign-in methods', words: 'google apple email code password passkey log in' }], component: part(() => import('./Account').then((m) => m.Account)) })
