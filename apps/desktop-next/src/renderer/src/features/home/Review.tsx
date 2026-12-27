import { useState } from 'react'
import { Button, Dialog, Input } from '@/ui'
import { reviewNumber } from './reviewLink'

/** Which pull request to review, by its link. */
export function ReviewDialog({ onPick, onClose }: { onPick(url: string): void; onClose(): void }) {
  const [link, setLink] = useState('')
  const found = reviewNumber(link)
  const pick = () => {
    if (!found) return
    onPick(link.trim())
    onClose()
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title="Review a pull request"
      description="Nexus checks it out in your review folder."
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={!found} onClick={pick}>
            Review
          </Button>
        </>
      }
    >
      <Input autoFocus aria-label="Pull request link" placeholder="Paste its link" value={link} onChange={(event) => setLink(event.target.value)} onKeyDown={(event) => event.key === 'Enter' && pick()} />
      {!!link.trim() && !found && <p className="mt-2 text-xs text-muted-foreground">No match. Paste the pull request&apos;s link.</p>}
    </Dialog>
  )
}
