import { defineOverlay, part } from '@/models/registry'

declare module '@/models/registry' {
  interface Overlays {
    'team-sessions': { person?: string }
  }
}
defineOverlay({ id: 'team-sessions', component: part(() => import('./TeamSessions').then((m) => m.TeamSessions)) })
