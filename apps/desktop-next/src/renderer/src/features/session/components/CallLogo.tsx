import { Suspense } from 'react'
import { part } from '@/models/registry'

const Logo = part(() => import('./ServiceLogo').then((m) => m.ToolLogo))

/** The logo of the service that a call goes to, before its words. It loads late, so its place is there from the start. */
export const CallLogo = ({ service }: { service: string }) => (
  <span aria-hidden className="flex size-4 shrink-0 items-center justify-center">
    <Suspense>
      <Logo service={service} />
    </Suspense>
  </span>
)
