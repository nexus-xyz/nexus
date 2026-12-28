import type { Write } from '@shared/nexus-agent/cards'
import { WRITE_FEATURE } from '@shared/nexus-agent/words'
import { showHidden } from '@shared/links'
import type { Prompt } from '@/models/sessions'

// What Nexus wants to do elsewhere, as its card says it. All that would go out is said: what the card has no place of
// its own for is listed by its name.

/** The write that a prompt asks about. Undefined: it asks something else, or its event is not here. */
export const writeIn = (prompt: Prompt): Write | undefined => (prompt.feature === WRITE_FEATURE && prompt.ask?.input.card === prompt.requestId ? (prompt.ask.input as unknown as Write) : undefined)

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()
const said = (value: unknown): string => (typeof value === 'string' ? value : Array.isArray(value) && value.every((one) => typeof one !== 'object') ? value.join(', ') : JSON.stringify(value, null, 2))
/** `start_time` → `Start time`. */
const label = (name: string) => {
  const words = name.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[_-]+/g, ' ').toLowerCase()
  return words.charAt(0).toUpperCase() + words.slice(1)
}

/** Every argument that the card does not show already, as `[name, value]`. */
export function restOf({ arguments: all, to, text, edit }: Write): [string, string][] {
  const names = to.map(({ name }) => name)
  return Object.entries(all).flatMap(([name, value]): [string, string][] => {
    if (value === null || value === undefined || value === '' || (Array.isArray(value) && value.length === 0)) return []
    if (typeof value === 'string' && text !== undefined && value === text) return []
    const list = Array.isArray(value) ? value : [value]
    // Only when it is just the people who stand above it.
    if (/^(to|recipients?)$/i.test(name) && names.length === list.length && list.every((one) => typeof one === 'string' && names.some((each) => same(each, one)))) return []
    return [[edit.find((field) => field.name === name)?.label ?? label(name), showHidden(said(value))]]
  })
}

/** What the fields hold now, as text. */
export const fieldsOf = ({ edit, arguments: all }: Write): Record<string, string> => Object.fromEntries(edit.map(({ name }) => [name, all[name] === undefined || all[name] === null ? '' : said(all[name])]))

/** What was changed, as the service takes it. A string: why it cannot go. */
export function changesOf(write: Write, now: Record<string, string>): Record<string, unknown> | string {
  const before = fieldsOf(write)
  const changes: Record<string, unknown> = {}
  for (const { name, label, kind, required } of write.edit) {
    const text = now[name] ?? ''
    if (required && !text.trim()) return `${label} cannot be empty.`
    if (text === before[name]) continue
    changes[name] = kind === 'addresses' && Array.isArray(write.arguments[name]) ? text.split(/[,;\n]/).map((one) => one.trim()).filter(Boolean) : text
  }
  return changes
}

/** "Expires in 12 min". Undefined: it does not say when. */
export function expiresIn(expiresAt: string | undefined, now: number): string | undefined {
  if (!expiresAt) return undefined
  const minutes = Math.ceil((Date.parse(expiresAt) - now) / 60_000)
  if (minutes <= 0) return 'Expired'
  return minutes < 60 ? `Expires in ${minutes} min` : `Expires in ${Math.round(minutes / 60)} h`
}

/** An amount as money. The service sends "540.00". */
export const amountOf = (usd: string): string => (/^\d+(\.\d+)?$/.test(usd) ? `$${Number(usd).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 6 })}` : usd)
