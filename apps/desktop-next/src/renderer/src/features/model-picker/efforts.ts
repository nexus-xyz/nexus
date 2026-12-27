import type { Choice } from '@shared/nexus-kit/protocol/types'

/** A level as people say it: an engine's own name for one is "XHigh". */
export const effortName = (levels: readonly Choice[] | undefined, value: string) => (value === 'xhigh' ? 'Extra high' : (levels?.find((level) => level.value === value)?.name ?? value.charAt(0).toUpperCase() + value.slice(1)))

/** What can be picked: the model's own level, each of its levels, and one that is set though the model offers it no more. */
export const effortsOf = (levels: readonly Choice[], effort: string | null | undefined) => {
  const values = levels.map(({ value }) => value)
  const all = effort && !values.includes(effort) ? [...values, effort] : values
  return all.length ? ['', ...all].map((value) => ({ value, label: value ? effortName(levels, value) : 'Default' })) : []
}

/** What the model button says after the model: the level, also when it is the model's own. Nothing for a model with no levels. */
export const effortWord = (levels: readonly Choice[] | undefined, value: string | null | undefined) => (value && value !== 'default' ? effortName(levels, value) : levels?.length ? 'Default' : undefined)
