import { defineSlot, part } from '@/models/registry'

defineSlot({ slot: 'session.header', id: 'follow', order: 0, fixed: true, component: part(() => import('./Watcher').then((m) => m.Watcher)) })
