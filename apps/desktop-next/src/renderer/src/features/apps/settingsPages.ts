import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({ account: true, row: 'apps', id: 'apps', label: 'Apps', visible: (a) => !!a.features.apps, words: 'hosted apps hosting deploy website vercel deployment monthly cap', component: part(() => import('./Apps').then((m) => m.Apps)) })
