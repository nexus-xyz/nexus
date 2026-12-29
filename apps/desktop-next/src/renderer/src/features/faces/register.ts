import { defineOverlay, part } from '@/models/registry'
import { PHOTO_DIALOG } from '.'

declare module '@/models/registry' {
  interface Overlays {
    photo: object
  }
}

defineOverlay({ id: PHOTO_DIALOG, component: part(() => import('./PhotoDialog').then((m) => m.PhotoDialog)) })
