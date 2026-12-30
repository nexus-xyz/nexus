import { useQueryClient } from '@tanstack/react-query'
import { useEffect, useReducer, useRef, useState } from 'react'
import { useAccount } from '@/models/account'
import { flushKept, kept, mayKeep } from '@/models/kept'
import { notify } from '@/models/notices'
import type { Content } from './content'
import { Draft, type DraftServer, shaOf, type Unsent } from './draft'
import { draftServer, listen } from './server'

/** Edits that did not reach the server, by page. */
const useUnsent = kept<Unsent>('page-edits', { words: true })
/** The colours of the cursors: those of notes. The others get the colour itself, also on the website. */
const TINTS = ['apricot', 'ice', 'mint', 'iris', 'orchid']
const tint = () => getComputedStyle(document.documentElement).getPropertyValue(`--color-note-${TINTS[Math.floor(Math.random() * TINTS.length)]}`).trim()
/** How long Done waits for the page's new version to be in the lists. */
const LISTS = 3_000

/** The last texts of a page that this window read or showed to readers, by their hash: a canvas names what it shows that way. */
const TEXTS = 8
function known(server: DraftServer) {
  const texts = new Map<string, string>()
  const note = async (text: string) => {
    const sha = await shaOf(text)
    texts.delete(sha)
    texts.set(sha, text)
    if (texts.size > TEXTS) texts.delete(texts.keys().next().value!)
  }
  const source = async (version: number) => {
    const text = await server.source(version)
    await note(text)
    return text
  }
  return { textOf: (sha: string) => texts.get(sha), server: { ...server, source, preview: async (text, base) => (await note(text), server.preview(text, base)) } satisfies DraftServer }
}
const nothing = () => undefined
const noSource = () => Promise.reject(new Error('The page is not open.'))

/** How a format is edited, when not as text. `pause`: from the last change to a new version, in ms. */
export interface How {
  content: Content
  pause: number
}

/**
 * The shared draft of a page, for as long as the view is there. `shown`: readers see newer text now. `how` does not
 * change. Leaving it, in any way, saves what is left.
 */
export function usePageDraft(page: string, shown: () => void = nothing, how?: How) {
  const client = useQueryClient()
  const [tries, setTries] = useState(0)
  const [made, setMade] = useState<{ draft: Draft; textOf(sha: string): string | undefined; sourceOf(version: number): Promise<string>; leave(): Promise<void> }>()
  const [failure, setFailure] = useState<string>()
  const [, draw] = useReducer((n: number) => n + 1, 0)
  const tell = useRef(shown)
  useEffect(() => void (tell.current = shown))
  useEffect(() => {
    const { auth } = useAccount.getState()
    const name = (auth.status === 'signed-in' && auth.account.userName) || 'Someone'
    void mayKeep()
    const over = new AbortController()
    let seen = ''
    const show = (sha: string) => {
      if (!sha || sha !== seen) tell.current()
      seen = sha
    }
    const { server, textOf } = known(draftServer(page, () => draft.hears || show('')))
    const draft: Draft = new Draft(
      server,
      { name, color: tint() },
      { read: () => useUnsent.getState()[page], write: (unsent) => useUnsent.put(page, unsent) },
      how && { pause: how.pause },
      how?.content,
    )
    draft.subscribe(draw)
    let left: Promise<void> | undefined
    const leave = () =>
      (left ??= (async () => {
        over.abort()
        window.removeEventListener('pagehide', hold)
        window.removeEventListener('online', look)
        const all = await draft.stop()
        if (draft.problem) notify(`Couldn't save your edits. ${draft.problem} They are there when you edit this page again.`, { tone: 'error' })
        else if (!all) notify("Couldn't reach Nexus. Your edits are kept on this device and are sent when you edit this page again.", { tone: 'error' })
        await client.invalidateQueries({ queryKey: ['library'] })
      })())
    const hold = () => (draft.hold(), flushKept())
    const look = () => (void draft.flush(), draft.look())
    window.addEventListener('pagehide', hold)
    window.addEventListener('online', look)
    void listen(
      page,
      {
        hears: (yes) => {
          // What was said while nobody listened.
          if (yes && !draft.hears) draft.look()
          draft.hears = yes
        },
        events: (events) =>
          events.forEach((event) => {
            if (event.type === 'preview') return show(event.sha)
            if (event.type === 'version') show(event.sha)
            draft.receive(event)
          }),
      },
      over.signal,
    )
    void draft.start().then(
      () => over.signal.aborted || setMade({ draft, textOf, sourceOf: server.source, leave }),
      (error: Error) => over.signal.aborted || setFailure(error.message),
    )
    return () => {
      setMade(undefined)
      setFailure(undefined)
      void leave()
    }
  }, [client, page, tries, how])
  return {
    draft: made?.draft,
    textOf: made?.textOf ?? nothing,
    sourceOf: made?.sourceOf ?? noSource,
    failure,
    again: () => setTries((n) => n + 1),
    /** Saves, and waits until the page around it knows of the version. */
    leave: async () => made && Promise.race([made.leave(), new Promise((go) => setTimeout(go, LISTS))]),
  }
}
