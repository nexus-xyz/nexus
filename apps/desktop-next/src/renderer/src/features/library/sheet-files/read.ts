import { type Sheet, SHEET_LIMITS } from '@shared/nexus-kit/sheet'

/** A sheet from a file, and what of the file is not in it. */
export interface Read {
  sheet: Sheet
  notes: string[]
}

/** `name` as a tab can have it. */
export function cleanName(name: string, taken: readonly string[] = [], most: number = SHEET_LIMITS.nameChars): string {
  const cut = (text: string, room: number) => [...text].slice(0, room).join('')
  const base = cut(name.replace(/[\\/?*[\]:]/g, ' ').replace(/\s+/g, ' ').trim().replace(/^'+|'+$/g, ''), most).trim() || 'Sheet1'
  const has = (one: string) => taken.some((other) => other.toLowerCase() === one.toLowerCase())
  let next = base
  for (let n = 2; has(next); n++) next = `${cut(base, most - ` (${n})`.length).trim()} (${n})`
  return next
}

/** The words of a file, in the letters it was written in. */
export function wordsOf(bytes: Uint8Array): string {
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return new TextDecoder('utf-16le').decode(bytes)
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return new TextDecoder('utf-16be').decode(bytes)
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  } catch {
    return new TextDecoder('windows-1252').decode(bytes)
  }
}
