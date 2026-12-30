import { Button, Dialog } from '@/ui'

/** Before an incognito chat with messages closes: nothing can open it again. */
export function CloseDialog({ open, onKeep, onClose }: { open: boolean; onKeep(): void; onClose(): void }) {
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !next && onKeep()}
      title="Delete this incognito chat?"
      description="Nexus keeps no copy, so you can't open it again. Copy anything you need first."
      footer={
        <>
          <Button onClick={onKeep}>Keep chatting</Button>
          <Button variant="danger" onClick={onClose}>
            Delete and close
          </Button>
        </>
      }
    />
  )
}
