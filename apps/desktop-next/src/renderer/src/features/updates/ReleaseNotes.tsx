import { useDesktop } from '@/models/desktop'
import type { OverlayProps } from '@/models/registry'
import { Button, Dialog } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { download, restart } from './restart'

export function ReleaseNotes({ version, notes, close }: OverlayProps<'release-notes'>) {
  const byHand = useDesktop((s) => s.state?.updatesByHand)
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={`Nexus ${version}`}
      description={byHand ? 'Available. Download it, then open the file to install it.' : 'Ready to install. It installs when you restart Nexus.'}
      footer={
        <>
          <Button onClick={close}>Later</Button>
          <Button variant="primary" onClick={() => void (byHand ? download() : restart())}>
            {byHand ? 'Download' : 'Restart to update'}
          </Button>
        </>
      }
    >
      <div tabIndex={0} role="region" aria-label="Release notes" className="scroll-y selectable -mx-5 max-h-[50vh] px-5 text-sm">
        <Markdown text={notes} />
      </div>
    </Dialog>
  )
}
