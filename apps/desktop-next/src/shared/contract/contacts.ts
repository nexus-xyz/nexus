import type { ContactsFound } from '../contacts'

// This Mac's contacts and its Messages, for a text that Nexus prepared (src/main/contacts.ts).

export interface ContactsApi {
  /** Who `to` can mean. `ask`: the person pressed the button that lets macOS ask them, the first time. */
  'app.contacts': { params: { to: string; ask?: boolean }; result: ContactsFound }
  /** Opens Messages with the text in its box. The person sends it there. False: it did not open. */
  'app.message': { params: { number?: string; text: string }; result: boolean }
  /** The system's own page that says which apps may read the contacts. */
  'app.contacts.settings': { params: void; result: void }
}
