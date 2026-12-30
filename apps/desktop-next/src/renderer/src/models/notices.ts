import { plainError } from '@/lib/errorWords'
import { unanswered } from '@/services/unanswered'
import { scopedStore } from './scope'

/** A short message at the bottom right that goes away by itself. */
export interface Notice {
  id: number
  tone: 'neutral' | 'success' | 'error'
  title: string
  description?: string
  /** It stays until the person closes it. */
  stays?: boolean
  /** One thing to do about it, such as Undo. */
  action?: { label: string; run(): void }
  /** A quieter second answer beside `action`, such as Not now. Either one closes the notice. */
  other?: { label: string; run(): void }
  /** What it is about. The next one about the same thing takes its place. */
  about?: string
}

let next = 1
export const useNotices = scopedStore<readonly Notice[]>(() => [], { early: true })

export const notify = (title: string, { tone = 'neutral', description, stays, action, other, about }: Partial<Omit<Notice, 'id' | 'title'>> = {}) =>
  useNotices.setState((notices) => [...notices.filter((one) => !about || one.about !== about), { id: next++, tone, title, description, stays, action, other, about }].slice(-3), true)
export const dismissNotice = (id: number) => useNotices.setState((notices) => notices.filter((notice) => notice.id !== id), true)

/** The thing that it was about is over, and there is nothing more to say. */
export const dropAbout = (about: string) => useNotices.setState((notices) => notices.filter((notice) => notice.about !== about), true)

export const NOT_STARTED = "Couldn't start the session"
/** What it said is over: the person tries it again. */
export const dropNotices = (title: string) => useNotices.setState((notices) => notices.filter((notice) => notice.title !== title), true)

/** A notice for work that takes a while. Answers what takes it away. */
export function working(title: string): () => void {
  const id = next
  notify(title, { stays: true })
  return () => dismissNotice(id)
}

/** `catch(failed("Couldn't rename the session"))`. */
export const failed = (title: string) => (error: unknown) =>
  unanswered(error)
    ? notify('No reply yet', { tone: 'error', description: `We asked to ${title.replace(/^Couldn['’]t /, '')}, and it may have worked. You can try again safely: it won't be done twice.` })
    : notify(title, { tone: 'error', description: plainError(error instanceof Error ? error.message : String(error)).words })
