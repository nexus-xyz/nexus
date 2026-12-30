import type { Bot, BotChange, Trust } from '@shared/rest/bots'

// Editing a bot: what is sent, and what somebody else changed while the form was open.

export interface Edit {
  name: string
  job: string
  projects: string[]
  trust: Trust
  audience: 'projects' | 'private'
}
export type Field = keyof Edit

const FIELDS = ['name', 'job', 'projects', 'trust', 'audience'] as const
export const FIELD_WORDS: Record<Field, string> = { name: 'name', job: 'instructions', projects: 'projects', trust: 'trust', audience: 'visibility' }

export const editOf = ({ name, job, projects, trust, audience }: Bot): Edit => ({ name, job, projects, trust, audience: audience === 'private' ? 'private' : 'projects' })

const same = (a: Edit[Field], b: Edit[Field]) => (typeof a === 'string' ? a.trim() === (b as string).trim() : a.length === (b as string[]).length && a.every((id) => (b as string[]).includes(id)))

/** Only what the person changed: what they left alone stays as the server has it, such as where the bot runs. */
export function changesOf(opened: Edit, typed: Edit): BotChange {
  return Object.fromEntries(FIELDS.filter((field) => !same(opened[field], typed[field])).map((field) => [field, typeof typed[field] === 'string' ? (typed[field] as string).trim() : typed[field]]))
}

/** The form, brought up to what the bot is now. `clash`: fields that the person and somebody else changed. */
export function meet(opened: Edit, typed: Edit, now: Edit): { typed: Edit; clash: Field[] } {
  const touched = (field: Field) => !same(opened[field], typed[field])
  const keep = <F extends Field>(field: F): Edit[F] => (touched(field) ? typed[field] : now[field])
  return {
    typed: { name: keep('name'), job: keep('job'), projects: keep('projects'), trust: keep('trust'), audience: keep('audience') },
    clash: FIELDS.filter((field) => touched(field) && !same(opened[field], now[field]) && !same(typed[field], now[field])),
  }
}
