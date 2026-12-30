import { Shapes } from 'lucide-react'
import { defineRoute, navigate } from '@/models/navigation'
import { defineCommand, part } from '@/models/registry'

declare module '@/models/navigation/route' {
  interface Routes {
    gallery: object
  }
}
defineRoute({ id: 'gallery', path: '/gallery', title: 'Gallery', restore: false, component: part(() => import('./Gallery').then((m) => m.Gallery)) })
// For the people who build the app. The menu has it in a dev build.
defineCommand({ id: 'gallery.open', label: 'Gallery', icon: Shapes, palette: import.meta.env.DEV, run: () => navigate('gallery') })
