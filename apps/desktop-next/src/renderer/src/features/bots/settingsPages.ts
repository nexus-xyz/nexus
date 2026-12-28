import { Hexagon } from 'lucide-react'
import { defineSettingsSection, part } from '@/models/registry'

defineSettingsSection({ id: 'bots', label: 'Bots', icon: Hexagon, row: 'bots', account: true, order: 10, visible: (access) => !!access.features.bots, words: 'automation schedule', component: part(() => import('./Bots').then((m) => m.Bots)) })
