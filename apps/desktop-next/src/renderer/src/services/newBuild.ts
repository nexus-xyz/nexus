// A tab that stays open for days outlives the files it was made of: the website keeps only the newest build. A part
// that loads later is then gone, and a fresh page has it again (docs/WEB.md, "A new build").

const AT = 'nexus.reloadedAt'
/** A second try sooner than this would be a loop: the file is missing for another reason. */
const AGAIN = 60_000

/** The file that did not come, where the browser says which (Safari does not). */
const missing = (event: Event) => /https?:\/\/\S+?\.(?:js|css)\b/.exec(String((event as Event & { payload?: Error }).payload?.message))?.[0]

/** The files that a `<link>` was to bring ahead of a part, and that did not come. */
const broken = new Set<string>()
/** Safari keeps such a failure for as long as the tab lives, also over a reload: the part then fails again, and nothing
 *  was asked for. Asked for afresh, the file takes its place. Rejects while they cannot come. */
const mend = () => Promise.all([...broken].map((file) => fetch(file, { cache: 'reload' }).then((answer) => answer.arrayBuffer())))

/** Loads the page again when a part of it is gone. Not without a network: then the page that is here is all there is. Not
 *  for a file that is there: only its way here broke, and the part asks again (models/registry/part.ts). A reload would
 *  break off what the person has just sent. */
export function reloadWhenOld(): void {
  let asking = false
  // A page that the person leaves breaks off what it was loading. That is no missing part.
  let leaving = false
  for (const name of ['beforeunload', 'pagehide']) window.addEventListener(name, () => (leaving = true))
  window.addEventListener('pageshow', () => (leaving = false))
  // An error of an element goes to nobody but itself and who listens on the way down.
  window.addEventListener('error', ({ target }) => target instanceof HTMLLinkElement && target.rel === 'modulepreload' && broken.add(target.href), true)
  window.addEventListener('vite:preloadError', (event) => {
    if (asking || leaving || !navigator.onLine || Date.now() - Number(sessionStorage.getItem(AT) ?? 0) < AGAIN) return
    asking = true
    const head = (address: string) => fetch(address, { method: 'HEAD', cache: 'no-store' }).then(({ ok }) => ok)
    const file = missing(event)
    Promise.all([head(location.href), file ? head(file) : false])
      .then(async ([site, there]) => {
        if (!site || there) return
        await mend()
        if (leaving) return
        sessionStorage.setItem(AT, String(Date.now()))
        location.reload()
      })
      .catch(() => {})
      .finally(() => (asking = false))
  })
}

/** Loads the page again when the website and its files answer. False: they do not, so the page that is here is all there is. */
export async function loadPageAgain(): Promise<boolean> {
  if (!location.protocol.startsWith('http')) return false
  try {
    if (!(await fetch(location.href, { method: 'HEAD', cache: 'no-store' })).ok) return false
    await mend()
  } catch {
    return false
  }
  location.reload()
  return true
}
