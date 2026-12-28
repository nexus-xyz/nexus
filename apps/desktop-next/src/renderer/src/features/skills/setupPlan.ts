// From the picked rows to what to save (GPUI's nexus-importers plan.rs): a row Nexus already has is skipped, never
// overwritten.
import type { SetupFound } from '@shared/contract/setup'

const MAX_INSTRUCTIONS = 64 * 1024

export function already(row: SetupFound, skills: string[], instructions: string) {
  if (row.kind === 'skill') return skills.some((name) => name.toLowerCase() === row.name) ? 'A skill with this name is already in Nexus' : ''
  if (row.kind === 'instructions') return instructions.includes(row.content.trim()) ? 'Already in your instructions' : ''
  return row.why ?? ''
}

export function plan(rows: SetupFound[], skills: string[], instructions: string) {
  const names = new Set<string>()
  const save: SetupFound[] = []
  const skipped: string[] = []
  let text = instructions
  for (const row of rows) {
    if (row.kind === 'mcp' || already(row, skills, text)) continue
    if (row.kind === 'skill') {
      if (names.has(row.name)) skipped.push(`${row.name}: another selected skill has the same name`)
      else save.push(row)
      names.add(row.name)
    } else text = `${text.trimEnd()}${text.trim() ? '\n\n' : ''}## From ${row.source}: ${row.origin}\n\n${row.content.trim()}\n`
  }
  const added = text !== instructions
  if (added && new TextEncoder().encode(text).length > MAX_INSTRUCTIONS) {
    skipped.push('Your instructions would be over 64 KiB. Select fewer files.')
    return { skills: save, instructions: null, skipped }
  }
  return { skills: save, instructions: added ? text : null, skipped }
}
