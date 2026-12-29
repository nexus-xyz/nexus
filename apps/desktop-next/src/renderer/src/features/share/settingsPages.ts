import { defineSettingsSection, part } from '@/models/registry'

// Beside the rules of external sharing, which are in General.
defineSettingsSection({ account: true, row: 'general', id: 'external-shares', label: 'External shares', order: 11, visible: (a) => a.can('artifacts.manage_external'), words: 'shared outside organization artifacts pages sessions public links guests who can open reported reports access requests revoke stop sharing', component: part(() => import('./ExternalShares').then((m) => m.ExternalShares)) })
