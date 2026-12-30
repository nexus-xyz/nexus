import { type ComponentProps, Suspense } from 'react'
import { part } from '@/models/registry'
import { ViewBar } from '@/ui'
import type * as Ide from './Ide'

export { OpenEditor, ProjectChips } from './ProjectChips'

// The parts of the IDE that the window lays out. They load with the first IDE, not with the window.

const Bar = part<ComponentProps<typeof Ide.IdeBar>>(() => import('./Ide').then((m) => m.IdeBar))
const Files = part<ComponentProps<typeof Ide.IdeFiles>>(() => import('./Ide').then((m) => m.IdeFiles))
const Edge = part(() => import('./Ide').then((m) => m.IdeEdge))

export const IdeBar = (props: ComponentProps<typeof Ide.IdeBar>) => (
  <Suspense fallback={<ViewBar />}>
    <Bar {...props} />
  </Suspense>
)
export const IdeFiles = (props: ComponentProps<typeof Ide.IdeFiles>) => (
  <Suspense fallback={<div className="flex-1" />}>
    <Files {...props} />
  </Suspense>
)
export const IdeEdge = () => (
  <Suspense>
    <Edge />
  </Suspense>
)
