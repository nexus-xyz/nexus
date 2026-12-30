import { useRef, useState } from 'react'
import { useSignedIn } from '@/models/account'
import { removeOwnPhoto, setOwnPhoto } from '@/models/faceFiles'
import { useFace } from '@/models/faces'
import { Avatar, Button, Dialog } from '@/ui'

const TYPES = ['image/jpeg', 'image/png', 'image/webp']

/** The middle of the picture as a square JPEG in base64. */
async function square(file: File): Promise<string> {
  if (!TYPES.includes(file.type)) throw new Error('Choose a JPEG, PNG or WebP photo.')
  const photo = await createImageBitmap(file).catch(() => {
    throw new Error("Couldn't read that photo. Choose another one.")
  })
  try {
    const canvas = document.createElement('canvas')
    canvas.width = canvas.height = 512
    const context = canvas.getContext('2d')
    if (!context) throw new Error("Couldn't resize your photo.")
    const side = Math.min(photo.width, photo.height)
    context.drawImage(photo, (photo.width - side) / 2, (photo.height - side) / 2, side, side, 0, 0, 512, 512)
    return canvas.toDataURL('image/jpeg', 0.9).slice('data:image/jpeg;base64,'.length)
  } finally {
    photo.close()
  }
}

/** The person's photo: choose a file, see the square that others will see, save it, or take it away. */
export function PhotoDialog({ close }: { close(): void }) {
  const account = useSignedIn()
  const me = account?.user
  const now = useFace(me)
  const file = useRef<HTMLInputElement>(null)
  const [chosen, setChosen] = useState<string>()
  const [busy, setBusy] = useState<'save' | 'remove'>()
  const [error, setError] = useState<string>()
  if (!me) return null
  const run = (what: 'save' | 'remove', work: () => Promise<void>) => {
    setBusy(what)
    setError(undefined)
    work().then(close, (failure: Error) => (setBusy(undefined), setError(failure.message)))
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title="Profile photo"
      description="People in your organization see it."
      footer={
        <>
          {now && !chosen && (
            <Button variant="ghost" className="mr-auto" loading={busy === 'remove'} disabled={!!busy} onClick={() => run('remove', () => removeOwnPhoto(me))}>
              Remove photo
            </Button>
          )}
          <Button variant="ghost" disabled={!!busy} onClick={close}>
            Cancel
          </Button>
          {chosen ? (
            <Button variant="primary" loading={busy === 'save'} disabled={!!busy} onClick={() => run('save', () => setOwnPhoto(me, chosen))}>
              Save
            </Button>
          ) : (
            <Button variant="primary" data-autofocus disabled={!!busy} onClick={() => file.current?.click()}>
              Choose photo
            </Button>
          )}
        </>
      }
    >
      <div className="flex flex-col items-center gap-3 py-2">
        <Avatar name={account.userName ?? account.email} src={chosen ? `data:image/jpeg;base64,${chosen}` : now} size={160} />
        {chosen && (
          <Button size="sm" variant="ghost" disabled={!!busy} onClick={() => file.current?.click()}>
            Choose another
          </Button>
        )}
        {error && (
          <p role="alert" className="text-center text-sm text-destructive">
            {error}
          </p>
        )}
      </div>
      <input
        ref={file}
        type="file"
        aria-label="Photo file"
        className="hidden"
        accept={TYPES.join(',')}
        onChange={(event) => {
          const picked = event.target.files?.[0]
          event.target.value = ''
          if (!picked) return
          setError(undefined)
          square(picked).then(setChosen, (failure: Error) => setError(failure.message))
        }}
      />
    </Dialog>
  )
}
