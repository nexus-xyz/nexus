import type { WebSay } from '@shared/contract'
import type { WebLog } from '@shared/contract'
import { addFiles } from '@/features/composer'
import { readDraft, writeDraft } from '@/models/drafts'
import { draftOf } from '@/models/ide'
import { failed, notify } from '@/models/notices'
import { closePane, toolShown } from '@/models/pane'
import { decode } from '@/models/workbench/bytes'
import { call } from '@/services/platform'

export async function openAddress(session: string, address: string, newTab = false) {
  const opened = await call('app.web.open', { session, address, newTab }).catch(() => false)
  if (!opened) notify("Can't open that address", { description: 'Only http and https addresses work here.', tone: 'error' })
  return opened
}
export const say = (session: string, words: WebSay) => void call('app.web.say', { session, say: words }).catch(failed("The Browser didn't answer"))

/** A picture of the page goes into the message. */
export async function takePicture(session: string) {
  try {
    const data = await call('app.web.screenshot', { session })
    if (!data) return notify("The page hasn't loaded yet")
    const bytes = decode(data)
    await addFiles(session, [new File([bytes], 'browser.jpg', { type: 'image/jpeg' })])
    notify('Screenshot added to your message')
  } catch (error) {
    failed("Couldn't take a screenshot")(error)
  }
}

export function detach(session: string) {
  void call('app.web.hold', { session, where: 'detached' }).then(() => toolShown(session) === 'browser' && closePane(session), failed("Couldn't open the window"))
}
export const holdHere = (session: string) => void call('app.web.hold', { session, where: 'here' }).catch(failed("Couldn't move the Browser"))

const quote = (session: string, words: string) => {
  const draft = draftOf(session)
  // A fence of the page's own words cannot end this one.
  writeDraft(draft, `${readDraft(draft)}\n~~~~\n${words.replaceAll('~~~~', '~ ~ ~ ~')}\n~~~~\n`.trimStart())
  notify('Added to your message')
}
export const addLogs = (session: string, url: string, logs: WebLog[]) => quote(session, `Console of ${url}\n${logs.map((log) => `${log.level}: ${log.text}${log.source ? ` (${log.source}:${log.line})` : ''}`).join('\n')}`)

/** The person points at an element of the page, and it goes into the message. */
export async function pickElement(session: string) {
  try {
    const picked = await call('app.web.pick', { session, on: true })
    if (picked) quote(session, `Element on ${picked.url}\nSelector: ${picked.selector}${picked.text ? `\nText: ${picked.text}` : ''}\n${picked.html}`)
  } catch (error) {
    failed("Couldn't pick an element")(error)
  }
}
export const stopPicking = (session: string) => void call('app.web.pick', { session, on: false }).catch(() => {})
