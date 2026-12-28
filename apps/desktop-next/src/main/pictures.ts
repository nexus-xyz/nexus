import { session, type Session } from 'electron'
import { log } from './log'

// Pictures from the web, for the app's own pages. The pages may not load any themselves (`img-src` in security.ts), so
// that no text can make them ask an address by itself. They ask here: for an avatar or a logo that Nexus gave them,
// for a website's icon, and for a picture in an answer after the person pressed it.

const LARGEST = 15 * 1024 * 1024
const ANSWERS_IN = 20_000

let own: Session | undefined
/** In memory only, with no cookie and no sign-in of the person. */
function store(): Session {
  if (own) return own
  own = session.fromPartition('pictures')
  own.setPermissionRequestHandler((_contents, _permission, answer) => answer(false))
  // Each step of a redirect too.
  own.webRequest.onBeforeRequest(({ url }, answer) => answer({ cancel: !url.startsWith('https://') }))
  return own
}

/** The picture as a `data:` address, or null when there is none to show. */
export async function picture(url: unknown): Promise<string | null> {
  if (typeof url !== 'string' || url.length > 8_000 || !/^https:\/\//i.test(url) || !URL.canParse(url)) return null
  const { username, password } = new URL(url)
  if (username || password) return null
  try {
    const answer = await store().fetch(url, { credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(ANSWERS_IN) })
    const type = /^image\/[\w.+-]+/i.exec(answer.headers.get('content-type') ?? '')?.[0]
    if (!answer.ok || !type || !answer.body) {
      await answer.body?.cancel()
      return null
    }
    const parts: Uint8Array[] = []
    let size = 0
    for await (const part of answer.body as unknown as AsyncIterable<Uint8Array>) {
      size += part.length
      if (size > LARGEST) return null
      parts.push(part)
    }
    return `data:${type.toLowerCase()};base64,${Buffer.concat(parts).toString('base64')}`
  } catch (error) {
    // Its address stays out of the log: it can hold a secret.
    log('info', `a picture didn't load: ${error instanceof Error ? error.name : 'unknown'}`)
    return null
  }
}
