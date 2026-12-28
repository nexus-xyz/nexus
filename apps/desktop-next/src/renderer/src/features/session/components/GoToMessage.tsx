import { useEffect } from 'react'
import { notify } from '@/models/notices'
import { useLive, useWantedMessage } from '@/models/sessions'
import { call } from '@/services/platform'

/** A link to one message of a cloud session: asks what it says, and goes there. */
export function GoToMessage({ session, message }: { session: string; message: string }) {
  const loaded = useLive(session, (s) => s.loaded)
  useEffect(() => {
    if (!loaded) return
    let left = false
    void call('noProject.message', { session, message }).then(
      (found) => {
        if (left) return
        if (found) useWantedMessage.setState({ session, at: found.line, later: found.later, words: found.line })
        else notify("Couldn't find that message")
      },
      () => left || notify("Couldn't open that message", { tone: 'error' }),
    )
    return () => void (left = true)
  }, [loaded, session, message])
  return null
}
