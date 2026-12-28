import { call } from '@/services/platform'
import type { LibraryRow } from '@shared/rest/library'

// A page's own picture, for a card of a page that the server has none of. The page opens once, out of sight, in the same
// closed frame as one that a person opens (PageFrame.tsx), draws itself, and goes. The pages host puts the script for
// that in each page, and it runs only in a frame of this name. A frame that stayed would be a process of its own for each card.

const NAME = 'nexus-picture'
const [WIDE, HIGH] = [1280, 800]
/** The page draws itself after 7 s at the latest, and has to load before that. */
const LATE = 12_000
const MOST = 3_000_000

/** What the frame says: its picture, null when it has none, undefined when it is about something else. */
export function pictureIn(data: unknown): string | null | undefined {
  const said = data as { nexusFrame?: unknown; type?: unknown; src?: unknown } | null
  if (typeof said !== 'object' || said?.nexusFrame !== 1) return undefined
  if (said.type === 'notice') return null
  if (said.type !== 'picture') return undefined
  // The page can send what it likes: only a picture is one.
  return typeof said.src === 'string' && said.src.length < MOST && /^data:image\/(webp|png);base64,[\w+/=]+$/.test(said.src) ? said.src : null
}

/** Null when the page could not draw itself. */
export async function selfPicture({ pageId, version }: LibraryRow, signal: AbortSignal): Promise<string | null> {
  const { url } = await call('library.frame', { kind: 'page', id: pageId, version: version || undefined })
  signal.throwIfAborted()
  if (!/^(https|data):/.test(url)) return null
  const frame = document.createElement('iframe')
  frame.name = NAME
  frame.inert = true
  frame.tabIndex = -1
  frame.setAttribute('aria-hidden', 'true')
  // Scripts only, as in PageFrame.tsx.
  frame.setAttribute('sandbox', 'allow-scripts')
  frame.referrerPolicy = 'no-referrer'
  // Inside the window, or the browser does not draw it.
  frame.style.cssText = `position:fixed;inset:0 auto auto 0;width:${WIDE}px;height:${HIGH}px;border:0;opacity:0;pointer-events:none;z-index:-1`
  const over = new AbortController()
  try {
    return await new Promise((done, failed) => {
      const until = { signal: over.signal }
      window.addEventListener(
        'message',
        ({ source, data }) => {
          if (!source || source !== frame.contentWindow) return
          const picture = pictureIn(data)
          if (picture !== undefined) done(picture)
        },
        until,
      )
      signal.addEventListener('abort', () => failed(signal.reason as Error), until)
      const timer = setTimeout(() => done(null), LATE)
      over.signal.addEventListener('abort', () => clearTimeout(timer))
      frame.src = url
      document.body.append(frame)
    })
  } finally {
    over.abort()
    frame.remove()
  }
}
