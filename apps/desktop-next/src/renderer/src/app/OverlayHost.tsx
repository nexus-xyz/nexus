import { type ComponentType, Suspense } from 'react'
import { closeOverlay, useOverlay } from '@/models/overlay'
import { overlays } from '@/models/registry'
import { useScopeEpoch } from '@/models/scope'

/** Draws the one open overlay. Its feature registered it with `defineOverlay`. */
export function OverlayHost() {
  const open = useOverlay((s) => s.open)
  const epoch = useScopeEpoch()
  const Part = open && (overlays.get(open.id)?.component as ComponentType<object> | undefined)
  return Part ? (
    <Suspense>
      {/* The registry has it since the start: it is not a new component. */}
      {/* eslint-disable-next-line react-hooks/static-components */}
      <Part key={`${epoch}:${open.id}`} {...open.props} {...{ close: closeOverlay }} />
    </Suspense>
  ) : null
}
