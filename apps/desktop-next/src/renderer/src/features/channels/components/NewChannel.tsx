import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { navigate } from '@/models/navigation'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog, FieldLabel, Input } from '@/ui'
import { refresh } from '../board'
import { channelName } from '../text'

/** A new channel that everyone in the organization reads. One that is there already is opened. */
export function NewChannel({ close }: OverlayProps<'new-channel'>) {
  const [name, setName] = useState('')
  const path = channelName(name)
  const create = useMutation({
    mutationFn: () => call('board.createChannel', { path: path! }),
    onSuccess: async () => {
      await refresh('directory')
      close()
      navigate('channel', { channel: path! })
    },
  })
  return (
    <Dialog
      open
      onOpenChange={(shut) => !shut && close()}
      title="New channel"
      description="Everyone in your organization can read and write in it."
      cancel="Cancel"
      footer={
        <Button variant="primary" disabled={!path} loading={create.isPending} onClick={() => create.mutate()}>
          Create
        </Button>
      }
    >
      <form
        onSubmit={(event) => {
          event.preventDefault()
          if (path && !create.isPending) create.mutate()
        }}
      >
        <FieldLabel label="Name">
          <Input autoFocus placeholder="design-reviews" maxLength={80} value={name} onChange={(e) => setName(e.target.value)} />
        </FieldLabel>
      </form>
      <p className="text-xs text-faint">{!name.trim() ? 'Small letters, numbers, dashes and underscores.' : path ? `It will be #${path}` : 'Start with a letter or a number, and use letters, numbers, dashes and underscores.'}</p>
      {create.isError && (
        <p role="alert" className="text-sm text-destructive">
          {create.error.message}
        </p>
      )}
    </Dialog>
  )
}
