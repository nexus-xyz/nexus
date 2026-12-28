import { type Contact, type ContactsFound, peopleFor } from '@shared/contacts'

// The contacts of a Mac, for the dev page. The first look finds that nobody was asked.

const ALL: Contact[] = [
  { given: 'Ana', family: 'Souza', nickname: '', phones: [['_$!<Mobile>!$_', '+351 912 555 010'], ['Work', '+351 21 555 0100']] },
  { given: 'Lee', family: 'Park', nickname: '', phones: [['_$!<Mobile>!$_', '+1 555 0142']] },
]
let asked = false
export function contacts({ to, ask }: { to: string; ask?: boolean }): ContactsFound {
  asked ||= ask === true
  return asked ? { access: 'granted', people: peopleFor(ALL, to) } : { access: 'ask', people: [] }
}
