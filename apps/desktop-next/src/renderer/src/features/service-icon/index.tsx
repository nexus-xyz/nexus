import { forwardRef, Suspense } from 'react'
import type { IconType } from '@/ui'
import { part } from '@/models/registry'

const Glyph = part(() => import('@/ui/ServiceMark').then((m) => m.ServiceGlyph))

/** The logo of a service, where the first load must not wait for it: its place is there from the start. */
export const ServiceIcon = ({ id, size = 16 }: { id: string; size?: number | string }) => (
  <span aria-hidden className="inline-flex shrink-0 items-center justify-center" style={{ width: size, height: size }}>
    <Suspense>
      <Glyph id={id} name={id} size="size-full" />
    </Suspense>
  </span>
)

/** The same where an icon goes: `<MenuItem icon={SLACK}>`. Make it once, outside of what draws. */
export const serviceIcon = (id: string): IconType =>
  forwardRef<SVGSVGElement, { size?: number | string }>(function ServiceLogo({ size }, _) {
    return <ServiceIcon id={id} size={size} />
  }) as unknown as IconType
