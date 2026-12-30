import { list, obj, str } from '../rest/read'
import { findOf } from './words'

// What a message to Nexus can carry beside its words: `/watch …` runs a skill, and `@Kim` names something of the
// person's own (crates/nexus-assistant/src/agent_composer.rs). Both stand in the text as the person sees it, so a
// message that waits, is edited or comes back after a restart keeps them. On the way out they become the service's
// `skill` and `context`: it reads each pick from the person's own data.

/** Each is a command that the service already obeys. `words`: it reads what stands after it, and needs some. */
export const SKILLS = [
  { id: 'brief', hint: 'What today looks like', words: false },
  { id: 'watch', hint: 'Get an alert when something changes', words: true },
  { id: 'remember', hint: 'Save a note to memory', words: true },
  { id: 'forget', hint: 'Forget the last note', words: false },
  { id: 'web', hint: 'Search the web', words: true },
  { id: 'handoff', hint: 'Start a session for it', words: true },
] as const

const KINDS = ['connector', 'project', 'person', 'note', 'conversation'] as const
export type ContextKind = (typeof KINDS)[number]
export interface ContextItem {
  kind: ContextKind
  id: string
  /** What stands after the `@`. No two items have the same. */
  name: string
  label: string
  detail?: string
}

/** The most that one message carries. */
const MOST = 8
const LABEL = 80
/** A note is its whole text: in a message its first words are enough. */
const NAME = 40

const line = (text: string) => text.replace(/\s+/g, ' ').trim()
const cut = (text: string, most: number) => (text.length > most ? `${text.slice(0, most - 1).trimEnd()}…` : text)
const short = (text: string) => (text.length > NAME ? text.slice(0, NAME + 1).replace(/\s+\S*$/, '').slice(0, NAME) : text).replace(/[\s.,;:!?]+$/, '')
// eslint-disable-next-line no-control-regex -- the service takes printable ones only
const isId = (id: string) => !!id.trim() && id.length <= 128 && !/[\u0000-\u001F\u007F]/.test(id)

/** The rows of `GET /agent/context`. One that does not read is left out. */
export function contextOf(body: unknown): ContextItem[] {
  const taken = new Set<string>()
  return list(obj(body).items).flatMap((one) => {
    const kind = KINDS.find((each) => each === one.kind)
    const label = cut(line(str(one.label)), LABEL)
    const base = short(label)
    if (!kind || !isId(str(one.id)) || !base) return []
    let name = base
    for (let n = 2; taken.has(name.toLowerCase()); n++) name = `${base} (${n})`
    taken.add(name.toLowerCase())
    const detail = cut(line(str(one.detail)), LABEL)
    return [{ kind, id: str(one.id), name, label, ...(detail && { detail }) }]
  })
}
/** The parts that could not be read. */
export const missingOf = (body: unknown): ContextKind[] => KINDS.filter((kind) => kind in obj(obj(body).errors))

export const mentions = (text: string) => /(^|\s)@\S/.test(text)

/** What the service is asked: the words, the skill, and what the words name. An `@` that names nothing stays a word. */
export function askOf(text: string, items: readonly ContextItem[]): { message: string; skill?: string; context?: { kind: ContextKind; id: string }[]; wrong?: string } {
  const find = findOf(text)
  if (find) return { message: find, skill: 'find' }
  const typed = /^\/([a-z]+)(?:\s+([\s\S]*))?$/.exec(text.trim())
  const skill = SKILLS.find(({ id }) => id === typed?.[1])
  const message = skill ? typed![2]?.trim() || text.trim() : text
  if (skill?.words && !typed![2]?.trim()) return { message, wrong: `Write what it is about after /${skill.id}.` }
  const lower = message.toLowerCase()
  const found = new Set<ContextItem>()
  for (const { index } of message.matchAll(/(?<=^|\s)@/g)) {
    const named = items.filter(({ name }) => lower.startsWith(name.toLowerCase(), index + 1) && !/^[\p{L}\p{N}_]/u.test(message.slice(index + 1 + name.length)))
    const longest = named.sort((a, b) => b.name.length - a.name.length)[0]
    if (longest) found.add(longest)
  }
  if (found.size > MOST) return { message, wrong: `A message to Nexus names ${MOST} things at most. This one names ${found.size}.` }
  return { message, ...(skill && { skill: skill.id }), ...(found.size && { context: [...found].map(({ kind, id }) => ({ kind, id })) }) }
}
