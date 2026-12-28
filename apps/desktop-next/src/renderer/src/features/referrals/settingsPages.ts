import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({ id: 'referrals', row: 'account', label: 'Referrals', account: true, order: 20, under: 'Invite people and earn credit', visible: (a) => a.can('referrals.read'), words: 'refer invite friends link share earn free month missions reward', component: part(() => import('./Referrals').then((m) => m.ReferralsPage)) })
