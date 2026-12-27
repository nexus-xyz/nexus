import { closePane, setMaximized } from '../pane'
import { pathOf } from '../navigation'
import { call } from '@/services/platform'
import { readJson, writeJson } from '@/services/persist'
import { scopedStore } from '../scope'
import { notify } from '../notices'
import { type FilesView, filesView, recallDrafts, setFilesView, unsavedCount } from './files'
import { flushKept, wordsLast } from '../kept'

// A tool of a session in a window of its own.

/** The tools that can move. */
export const DETACHABLE = new Set(['files', 'commands'])

const handover = (session: string) => `detach.${session}`

/** Leaves where this window is for the other one. False: unsaved words cannot move, and the person was told. */
function leave(session: string, tool: string) {
  if (tool !== 'files') return true
  // Unsaved words go by the drafts this device keeps: without those they stay here.
  const view = filesView(session)
  if (unsavedCount({ [session]: view }) && !wordsLast()) {
    notify('Save your changes first', { description: "Your organization doesn't allow saving on this computer, so unsaved changes can't move to another window." })
    return false
  }
  flushKept()
  writeJson(handover(session), { ...view, drafts: {} })
  return true
}
const forget = (session: string, tool: string) => tool === 'files' && setFilesView(session, () => ({ drafts: {}, discard: undefined }))

export async function detach(session: string, tool: string) {
  if (!leave(session, tool)) return
  await call('app.newWindow', { address: pathOf({ name: 'tool-window', params: { session, tool } }) })
  forget(session, tool)
  setMaximized(session, false)
  closePane(session)
}

// The windows tell each other which tool they hold, so the pane it came from can say so, show it and take it back. The
// window that holds one also holds a lock of that name: a closing window can't be trusted to send a last word, and its
// lock goes with it however it closes.

interface Word {
  kind: 'who' | 'here' | 'show' | 'return'
  session?: string
  tool?: string
}
const channel = typeof BroadcastChannel === 'function' ? new BroadcastChannel('nexus.detached') : undefined
const say = (word: Word) => channel?.postMessage(word)
const at = (session: string, tool: string) => `${session}/${tool}`
const lock = (session: string, tool: string) => `nexus.detached/${at(session, tool)}`
/** The tools that other windows hold. */
export const useElsewhere = scopedStore<Record<string, boolean | undefined>>(() => ({}))
export const isElsewhere = (s: Record<string, boolean | undefined>, session: string, tool: string) => !!s[at(session, tool)]
export const showElsewhere = (session: string, tool: string) => say({ kind: 'show', session, tool })
export const bringBack = (session: string, tool: string) => say({ kind: 'return', session, tool })

const awaited = new Set<string>()
channel?.addEventListener('message', ({ data }: MessageEvent<Word>) => {
  const { kind, session, tool } = data
  if (kind !== 'here' || !session || !tool) return
  useElsewhere.setState({ [at(session, tool)]: true })
  if (awaited.has(at(session, tool))) return
  awaited.add(at(session, tool))
  // Granted once the other window has let go of it.
  void navigator.locks.request(lock(session, tool), () => {
    awaited.delete(at(session, tool))
    useElsewhere.setState({ [at(session, tool)]: false })
    takeOver(session, tool)
  })
})
say({ kind: 'who' })

/** For the window that holds a tool: it answers the others until it closes. */
export function holdTool(session: string, tool: string) {
  const mine = new BroadcastChannel('nexus.detached')
  let held = false
  let done = false
  let release = () => {}
  const here = () => mine.postMessage({ kind: 'here', session, tool } satisfies Word)
  // It says so only once the lock is its own, or the other window would be granted it first.
  void navigator.locks.request(lock(session, tool), () => {
    if (done) return
    held = true
    here()
    return new Promise<void>((resolve) => (release = resolve))
  })
  mine.onmessage = ({ data }: MessageEvent<Word>) => {
    if (data.kind === 'who') return held ? here() : undefined
    if (data.session !== session || data.tool !== tool) return
    if (data.kind === 'show') window.focus()
    if (data.kind === 'return' && leave(session, tool)) {
      forget(session, tool)
      // A moment, so main has heard that nothing here is unsaved.
      setTimeout(() => window.close(), 100)
    }
  }
  return () => {
    done = true
    release()
    mine.close()
  }
}

/** In the new window: takes what the first one left. */
export function takeOver(session: string, tool: string) {
  if (tool !== 'files') return
  const left = readJson<FilesView | null>(handover(session), null)
  if (!left) return
  writeJson(handover(session), null)
  setFilesView(session, () => left)
  recallDrafts(session)
}
