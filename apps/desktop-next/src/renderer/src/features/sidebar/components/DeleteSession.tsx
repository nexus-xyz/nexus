import { useState } from 'react'
import { useCopyStays } from '@/models/fullDelete'
import { useUnpushed } from '@/models/unpushed'
import { navigate, useNavigation } from '@/models/navigation'
import type { OverlayProps } from '@/models/registry'
import { deleteSession, isBorrowed, isFolderGone, knownSession, sessionOf, type Asked } from '@/models/sessions'
import { Button, Dialog } from '@/ui'
import { wordsOfOne } from '../deleteWords'

/** "Delete “title”?": asked once, and once more when work that is only in its folder would go with it. */
export function DeleteSession({ session, close }: OverlayProps<'delete-session'>) {
  const [known] = useState(() => knownSession(session))
  const [asked, setAsked] = useState<Asked>()
  const [busy, setBusy] = useState(false)
  const { checking: looking, unsure } = useUnpushed([session])
  const { asking, stays } = useCopyStays([session])
  const checking = looking || asking
  if (!known) return null
  const { row, server } = known
  const cloud = server === 'cloud' && row.kind !== 'chat'
  const seen = unsure[0]?.work
  const lost = asked ?? seen
  const run = async () => {
    setBusy(true)
    // Work goes only when the person read that it is there. Where the app could not tell, the server looks first.
    let answer = await deleteSession(session, asked !== undefined || seen === 'uncommitted' || seen === 'unpushed')
    // It could not look either, and the person has read that already.
    if (typeof answer === 'object' && answer.asked === 'unchecked' && seen) answer = await deleteSession(session, true)
    setBusy(false)
    if (typeof answer === 'object') return setAsked(answer.asked)
    if (answer === 'deleted' && sessionOf(useNavigation.getState().route) === session) navigate('home')
    close()
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title={`Delete “${row.title}”?`}
      description={
        cloud
          ? checking
            ? "Checking for work that isn't on GitHub…"
            : wordsOfOne(lost, stays)
          : asked
            ? 'Its folder has uncommitted changes. They will be lost.'
            : row.kind === 'chat'
              ? 'The session and its history are deleted.'
              : isBorrowed(row) && !isFolderGone(session)
                ? 'The session and its history are deleted. The folder stays, as the other Nexus app uses it.'
                : isFolderGone(session)
                  ? 'The session and its history are deleted. Its branch stays.'
                  : 'The session and its history are deleted. Its branch and pull request stay on GitHub.'
      }
      footer={
        <>
          <Button disabled={busy} onClick={close}>Cancel</Button>
          <Button variant="danger" loading={busy} disabled={checking} onClick={() => void run()}>
            {lost ? 'Delete anyway' : 'Delete'}
          </Button>
        </>
      }
    />
  )
}
