import type { UpdateState } from '@shared/contract'
import { useDesktop } from '@/models/desktop'
import { notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { defineOverlay, part } from '@/models/registry'
import { surface } from '@/models/surface'

declare module '@/models/registry' {
  interface Overlays {
    'release-notes': { version: string; notes: string }
  }
}
defineOverlay({ id: 'release-notes', component: part(() => import('./ReleaseNotes').then((m) => m.ReleaseNotes)) })

/** Says once that a version is ready, or can be downloaded. Closing the notice puts it off: quitting installs a ready one anyway. */
let told = ''
function tell(update: UpdateState | undefined) {
  if ((update?.phase !== 'ready' && update?.phase !== 'available') || update.version === told) return
  const { version, notes } = update
  told = version
  const byHand = update.phase === 'available'
  notify(`Nexus ${version} is ${byHand ? 'available' : 'ready'}`, {
    stays: true,
    description: byHand ? 'Download it, then open the file to install it.' : 'It installs when you restart Nexus.',
    action: notes ? { label: "What's new", run: () => openOverlay('release-notes', { version, notes }) } : byHand ? { label: 'Download', run: download } : { label: 'Restart', run: restart },
  })
}
const restart = () => void import('./restart').then((m) => m.restart())
const download = () => void import('./restart').then((m) => m.download())
if (surface === 'app') useDesktop.subscribe(({ state }) => tell(state?.update))
