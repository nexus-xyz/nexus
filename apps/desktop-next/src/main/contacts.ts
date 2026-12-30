import { app, shell } from 'electron'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { type Contact, type ContactsFound, messagesUrl, peopleFor } from '@shared/contacts'
import type { ContactsApi } from '@shared/contract/contacts'

// macOS has the contacts behind a framework that Node cannot call, so the system's own script runner reads them, as in
// ./policy.ts. macOS counts that as this app reading them: it asks the person in this app's name, once, with the words
// of electron-builder.yml. A read before they answered waits for the answer.

const run = promisify(execFile)
const SETTINGS = 'x-apple.systempreferences:com.apple.preference.security?Privacy_Contacts'
/** A person takes as long as they take. */
const ANSWER_MS = 5 * 60_000

/** `to` and `ask` come as arguments: nothing that Nexus wrote is ever part of the script. */
export const SCRIPT = `
ObjC.import('Contacts')
function run([to, ask]) {
  const status = () => Number($.CNContactStore.authorizationStatusForEntityType(0))
  if (status() === 0 && ask !== 'ask') return JSON.stringify({ status: 0 })
  const text = (value) => (value.isNil() ? '' : String(ObjC.unwrap(value)))
  const keys = $(['givenName', 'familyName', 'nickname', 'phoneNumbers'])
  const found = $.CNContactStore.alloc.init.unifiedContactsMatchingPredicateKeysToFetchError($.CNContact.predicateForContactsMatchingName($(to)), keys, null)
  const contacts = found.isNil() ? [] : found.js.map((one) => ({
    given: text(one.givenName), family: text(one.familyName), nickname: text(one.nickname),
    phones: one.phoneNumbers.js.map((phone) => [text(phone.label), text(phone.value.stringValue)]),
  }))
  return JSON.stringify({ status: status(), contacts })
}`

/** What the script said. 3: allowed, 4: some contacts only, 0: not asked, the rest: refused. */
export function foundIn(said: string, to: string): ContactsFound {
  const { status, contacts = [] } = JSON.parse(said) as { status: number; contacts?: Contact[] }
  if (status === 0) return { access: 'ask', people: [] }
  return status === 3 || status === 4 ? { access: 'granted', people: peopleFor(contacts, to) } : { access: 'denied', people: [] }
}

async function find(to: string, ask: boolean): Promise<ContactsFound> {
  if (process.platform !== 'darwin') return { access: 'none', people: [] }
  // A build that is not packaged has no words for the question, and the system would end it.
  if (typeof to !== 'string' || !to.trim() || to.length > 80 || !app.isPackaged) return { access: 'denied', people: [] }
  try {
    const { stdout } = await run('/usr/bin/osascript', ['-l', 'JavaScript', '-e', SCRIPT, to, ask ? 'ask' : 'look'], { encoding: 'utf8', timeout: ask ? ANSWER_MS : 20_000 })
    return foundIn(stdout, to)
  } catch {
    return { access: 'denied', people: [] }
  }
}

type Handlers = { [M in keyof ContactsApi]: (params: ContactsApi[M]['params']) => Promise<ContactsApi[M]['result']> }
export const contactsHandlers: Handlers = {
  'app.contacts': ({ to, ask }) => find(to, ask === true),
  'app.message': async ({ number, text }) => {
    const url = process.platform === 'darwin' && typeof text === 'string' ? messagesUrl(number, text) : null
    if (!url) return false
    return shell.openExternal(url).then(
      () => true,
      () => false,
    )
  },
  'app.contacts.settings': async () => void (process.platform === 'darwin' && (await shell.openExternal(SETTINGS))),
}
