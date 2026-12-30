import { defineOverlay, part } from '@/models/registry'

declare module '@/models/registry' {
  interface Overlays {
    /** Hands an app over to the person's own Vercel account. */
    'claim-app': { id: string; name: string }
  }
}

defineOverlay({ id: 'claim-app', component: part(() => import('./ClaimApp').then((m) => m.ClaimApp)) })
