import { CatalogOffer } from '@/features/skills'
import type { OverlayProps } from '@/models/registry'
import { Dialog } from '@/ui'

/** `nexus://install/<handle>/<item>`: what the item does, and the person's own click to add it. */
export function Install({ handle, item, referrer, close }: OverlayProps<'install'>) {
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Add from a link" description={`${handle}/${item}. You opened a link to add this to Nexus.`} className="w-[min(560px,calc(100vw-32px))]">
      <div className="scroll-y -mx-5 max-h-[60vh] px-5 pb-1">
        <CatalogOffer handle={handle} slug={item} referrer={referrer ?? undefined} />
      </div>
    </Dialog>
  )
}
