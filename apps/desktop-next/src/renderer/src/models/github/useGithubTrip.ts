import { useEffect, useState } from 'react'
import { plain } from '@/models/desktop'
import { call } from '@/services/platform'
import { useGithub } from './useGithub'

/** How long the person's own account may take to show after the repositories of the same trip: two reads of it. */
const SAME_TRIP = 7_000
/** A person who left the browser open and went away: it stops asking. */
const GIVES_UP = 10 * 60_000

/** What GitHub gives this person, and the one way through the browser to what is missing: which repositories, and who the
 *  person is there. The first run and Settings > Cloud machines both take it. */
export function useGithubTrip() {
  const [waits, setWaits] = useState(false)
  const [error, setError] = useState<string>()
  const { app, accounts, own, need, error: unread } = useGithub(true, waits)
  /** The last page that opened, to open it again. */
  const [page, setPage] = useState<string>()
  /** GitHub was asked who the person is, in this go. */
  const [asked, setAsked] = useState(false)
  /** This trip brings the person's own account too. */
  const [both, setBoth] = useState(false)

  const open = async (url: string) => {
    setPage(url)
    await call('app.openExternal', { url })
  }
  const go = async (to: typeof need) => {
    setError(undefined)
    setPage(undefined)
    setWaits(true)
    try {
      if (to === 'repositories') {
        const { url, connects } = await call('org.installGithub')
        if (!url) throw new Error("Couldn't open GitHub's page. Try again.")
        setBoth(connects)
        return await open(url)
      }
      setAsked(true)
      const { url } = await call('connections.oauth', { connector: 'github' })
      if (!url) throw new Error("Couldn't open the approval page. Try again.")
      await open(url)
    } catch (refused) {
      setWaits(false)
      setError(`Couldn't open GitHub. ${plain(refused).message}`)
    }
  }
  const start = () => {
    setAsked(false)
    setBoth(false)
    void go(need)
  }
  const done = need === 'nothing' || need === 'admin'
  useEffect(() => {
    if (!waits || !done) return
    // They are in their browser. This is what they went there for.
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the end of a trip
    setWaits(false)
    void call('app.comeForward')
  }, [waits, done])
  useEffect(() => {
    if (!waits || need !== 'account' || asked) return
    // The repositories are picked. Their account comes with them; if it does not, GitHub says who they are with one more
    // page, which asks nothing when they are signed in there.
    const timer = setTimeout(() => void go('account'), both ? SAME_TRIP : 0)
    return () => clearTimeout(timer)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- as what is missing changes
  }, [waits, need])
  useEffect(() => {
    if (!waits) return
    const timer = setTimeout(() => setWaits(false), GIVES_UP)
    return () => clearTimeout(timer)
  }, [waits])
  const again = () => page && void open(page)
  return { app, accounts, own, need, unread, waits, asked, done, error, start, open, again, canReopen: !!page, stop: () => setWaits(false) }
}
