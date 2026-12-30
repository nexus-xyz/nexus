import type { ThreadChoice } from '@shared/threadPlans'
import type { Choice } from '@shared/nexus-kit/protocol/types'

export const defaults: ThreadChoice = { model: null, effort: null }
export type Setting = 'model' | 'effort'
export interface Command {
  field: Setting | 'command'
  search: string
}
type Entry = { value: string; label: string }

/** Only a command on its own line belongs to the picker. Keep quoted prose and code intact. */
export function command(text: string): Command | undefined {
  const match = /^(?:@nexus[ \t]+)?\/([a-z]*)(?:[ \t]+([^\n]*))?$/i.exec(text.trim())
  if (!match) return
  const word = match[1]!.toLowerCase()
  if (word === 'model' || word === 'effort') return { field: word, search: (match[2] ?? '').toLowerCase() }
  if (!match[2] && ('model'.startsWith(word) || 'effort'.startsWith(word))) return { field: 'command', search: word }
}

export function options({ field, search }: Command, choices?: { model: readonly Choice[]; effort: readonly Choice[] }): Entry[] {
  const entries = field === 'command' ? [{ value: 'model', label: '/model' }, { value: 'effort', label: '/effort' }]
    : [{ value: '', label: 'Default' }, ...(choices?.[field] ?? []).filter((item) => item.value && item.value !== 'default')
        .map((item) => ({ value: item.value, label: item.value === 'xhigh' ? 'Extra high' : item.name || item.value }))]
  return entries.filter(({ value, label }) => field === 'command' ? value.startsWith(search) : value.toLowerCase().includes(search) || label.toLowerCase().includes(search))
}

export function choose(choice: ThreadChoice, field: Setting, value: string): ThreadChoice {
  const next = value || null
  if (field === 'effort') return { ...choice, effort: next }
  return { model: next, effort: choice.model === next ? choice.effort : null }
}
