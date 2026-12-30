import { defineSlot, part } from '@/models/registry'

// Always reachable: it is how a person takes back what an agent holds.
defineSlot({ slot: 'session.header', id: 'secrets.active', order: 3, fixed: true, component: part(() => import('./ActiveSecrets').then((m) => m.ActiveSecretsButton)) })
