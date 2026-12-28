import type { ErrorSeen } from '@shared/errorReport'
import type * as Send from './send'

// Hears what broke in the page, in main and in the host. The rest loads with the first error (./send.ts). Nothing here
// throws or logs: a reporter that breaks would report itself.

const send = (run: (part: typeof Send) => void) => void import('./send').then(run).catch(() => {})

/** `caught`: by a view, so the window does not hear of it. `fatal`: the whole page is gone. */
export function brokeDown(error: unknown, { fatal = false, caught = false } = {}) {
  // The browser tells of what is no error too ("ResizeObserver loop"), with none.
  if (error instanceof Error) send((part) => part.saw(error, fatal, caught))
}
/** What was seen elsewhere, such as the crash of the run before. */
export const reportSeen = (seen: ErrorSeen[]) => send((part) => part.add(seen))

/** From the first line on: also a start that fails is heard. */
export function hearErrors() {
  window.addEventListener('error', ({ error }) => brokeDown(error))
  window.addEventListener('unhandledrejection', ({ reason }) => brokeDown(reason))
}
