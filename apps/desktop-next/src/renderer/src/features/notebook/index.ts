import { part, whole } from '@/models/registry'

export const Notebook = whole(part(() => import('./components/Notebook').then((m) => m.Notebook)))
