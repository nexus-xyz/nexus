import SCRIPT from './website.js?raw'
import type { Tab } from './browser'

// Runs the page script (./website.js) in a website, in a world apart from the site's own scripts.

/** Any number but 0, the site's own, and 999, Electron's. */
const WORLD = 1_710
const ANSWERS_IN = 4_000

export type PageCall = 'read' | 'describe' | 'control' | 'click' | 'type'

/** What the page says is a website's word: the caller checks its form. */
export async function onPage(tab: Tab, call: PageCall, ...args: string[]): Promise<unknown> {
  const { contents } = tab
  if (contents.isDestroyed()) throw new Error('The tab closed.')
  // Another site can be in the tab by the time this runs. The agent has no yes for that one.
  const host = URL.canParse(tab.url) ? new URL(tab.url).host : ''
  const words = args.map((arg) => JSON.stringify(arg)).join(', ')
  const code = `(() => { try { if (location.host !== ${JSON.stringify(host)}) throw Error('The page changed. Read it again.'); if (!globalThis.nexusPage) { ${SCRIPT} }; return JSON.stringify({ value: nexusPage.${call}(${words}) }) } catch (error) { return JSON.stringify({ error: String(error?.message ?? error) }) } })()`
  let timer: NodeJS.Timeout | undefined
  const late = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(() => reject(new Error('The page does not answer. It may show a dialog that waits for the person.')), ANSWERS_IN)
  })
  try {
    const text: unknown = await Promise.race([contents.executeJavaScriptInIsolatedWorld(WORLD, [{ code }]), late])
    if (typeof text !== 'string' || text.length > 1_000_000) throw new Error('The website gave an answer that cannot be read.')
    const { value, error } = JSON.parse(text) as { value?: unknown; error?: unknown }
    if (typeof error === 'string') throw new Error(error.slice(0, 500))
    return value
  } finally {
    clearTimeout(timer)
  }
}

/** Listens for whatever the person changes on the page: words, a paste, a drop, a choice, a ticked box. */
export const watchChanges = ({ contents }: Tab) =>
  void contents.executeJavaScriptInIsolatedWorld(WORLD, [{ code: `if (globalThis.nexusChanged === undefined) { globalThis.nexusChanged = false; for (const name of ['input', 'change', 'drop']) addEventListener(name, (event) => { if (event.isTrusted) globalThis.nexusChanged = true }, true) }` }]).catch(() => {})
/** Whether the person changed something on the page. One that does not say no counts. */
export const isChanged = ({ contents }: Tab): Promise<boolean> => contents.executeJavaScriptInIsolatedWorld(WORLD, [{ code: 'globalThis.nexusChanged' }]).then((said) => said !== false, () => true)

/** Waits for the person to point at an element, as long as it takes. Null: they gave up, or the page went away. */
export async function pickOnPage(tab: Tab, on: boolean): Promise<{ selector: string; text: string; html: string } | null> {
  const { contents } = tab
  if (contents.isDestroyed()) return null
  const code = `(() => { if (!globalThis.nexusPage) { ${SCRIPT} }; return nexusPage.${on ? 'pick' : 'unpick'}() })()`
  const left = new Promise<null>((resolve) => contents.once('did-start-navigation', () => resolve(null)))
  const picked = (await Promise.race([contents.executeJavaScriptInIsolatedWorld(WORLD, [{ code }]), left]).catch(() => null)) as Record<string, unknown> | null | undefined
  const { selector, text, html } = picked ?? {}
  if (typeof selector !== 'string' || typeof text !== 'string' || typeof html !== 'string') return null
  return { selector: selector.slice(0, 1_000), text: text.slice(0, 500), html: html.slice(0, 2_000) }
}
