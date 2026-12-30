// Who a text that Nexus prepared is for, among this Mac's contacts (crates/nexus-assistant/src/agent_texts.rs). The
// contacts are read and matched in this app's main process, and only those that match reach the page. None leaves the Mac.

export interface Contact {
  given: string
  family: string
  nickname: string
  /** Label and number, as Contacts has them. */
  phones: [string, string][]
}
export interface Person {
  name: string
  phones: { label: string; number: string }[]
}
/** `ask`: macOS was not asked yet. `none`: not a Mac. */
export interface ContactsFound {
  access: 'granted' | 'ask' | 'denied' | 'none'
  people: Person[]
}

const MOST = 5
const folded = (name: string) => name.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().split(/\s+/).filter(Boolean).join(' ')
const digits = (number: string) => number.replace(/\D/g, '')
/** The number to dial. `undefined`: it holds more than a number, and a part of it would be somebody else's. */
const dialled = (number: string): string | undefined => {
  const to = `${/^\D*\+/.test(number) ? '+' : ''}${digits(number)}`
  return /[\p{L}&=?;,]/u.test(number) || !/^\+?\d{2,20}$/.test(to) ? undefined : to
}

/** macOS keeps its own labels as `_$!<Mobile>!$_`. */
const labelOf = (label: string) => label.trim().replace(/^_\$!</, '').replace(/>!\$_$/, '').trim().toLowerCase() || 'phone'

/** 3: the whole name, 2: the first name, 1: each word starts one of the name's, 0: somebody else. */
function score(name: string, to: string): number {
  const [have, want] = [folded(name), folded(to)]
  if (!have || !want) return 0
  if (have === want) return 3
  const words = have.split(' ')
  if (words[0] === want) return 2
  return want.split(' ').every((part) => words.some((word) => word.startsWith(part))) ? 1 : 0
}

/** The people that `to` can mean, best first, each with a number. */
export function peopleFor(contacts: readonly Contact[], to: string): Person[] {
  return contacts
    .map(({ given, family, nickname, phones }) => {
      const name = [given.trim(), family.trim()].filter(Boolean).join(' ') || nickname.trim()
      const once = new Map(phones.filter(([, number]) => dialled(number)).map(([label, number]) => [digits(number), { label: labelOf(label), number: number.trim() }]).reverse() as [string, Person['phones'][number]][])
      return { rank: Math.max(score(name, to), score(nickname, to)), person: { name, phones: [...once.values()].reverse() } }
    })
    .filter(({ rank, person }) => rank > 0 && person.name && person.phones.length > 0)
    .sort((a, b) => b.rank - a.rank)
    .slice(0, MOST)
    .map(({ person }) => person)
}

/** Opens Messages with the text in its box. It sends nothing. Without a number the person picks who gets it. */
export function messagesUrl(number: string | undefined, text: string): string | null {
  const to = number === undefined ? '' : dialled(number)
  if (to === undefined || !text.trim() || text.length > 4_000) return null
  let body: string
  try {
    body = encodeURIComponent(text)
  } catch {
    // Half of a character.
    return null
  }
  // `encodeURIComponent` leaves these five.
  return `sms:${to}&body=${body.replace(/[!'()*]/g, (one) => `%${one.charCodeAt(0).toString(16).toUpperCase()}`)}`
}
