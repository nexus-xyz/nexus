import { type ComponentProps, useEffect, useState } from 'react'
import { ahead, settingsPages } from '@/models/registry'
import { Modal, SearchRow } from '@/ui'
import type { Palette as Whole } from './Palette'

// The palette is large and comes while the app is idle. From then on it is there at once, which a `part` is not: that waits
// a moment each first time. Pressed before that, its field is there alone, and what the person types stays in it.

let Palette: typeof Whole | undefined
const load = () => Promise.all([import('./Palette'), settingsPages()]).then(([m]) => (Palette = m.Palette))
ahead(load)

export function Search({ close, query = '' }: ComponentProps<typeof Whole>) {
  const [typed, setTyped] = useState(query)
  const [, setReady] = useState(!!Palette)
  useEffect(() => {
    if (!Palette) void load().then(() => setReady(true))
  }, [])
  if (Palette) return <Palette close={close} query={typed} />
  return (
    <Modal title="Search" onClose={close} className="top-[16vh] phone:top-[calc(var(--seen-top)+max(8px,env(safe-area-inset-top)))] w-[min(640px,calc(100vw-32px))]">
      <SearchRow large autoFocus aria-label="Search or jump to" placeholder="Search or jump to…" value={typed} onChange={(e) => setTyped(e.target.value)} />
    </Modal>
  )
}
