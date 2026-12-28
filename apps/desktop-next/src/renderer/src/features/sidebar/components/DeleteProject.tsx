import { useState } from 'react'
import { failed } from '@/models/notices'
import type { OverlayProps } from '@/models/registry'
import { Button, Dialog } from '@/ui'
import { removeProject } from '../projects'

export function DeleteProject({ project, close }: OverlayProps<'delete-project'>) {
  const [busy, setBusy] = useState(false)
  const run = () => {
    setBusy(true)
    removeProject(project).then(close, (error) => {
      failed("Couldn't delete the project")(error)
      close()
    })
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Delete this project?"
      description="The project is removed from your list and its sessions move to Archived. Its folder isn't deleted from your disk."
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button variant="danger" disabled={busy} onClick={run}>
            Delete
          </Button>
        </>
      }
    />
  )
}
