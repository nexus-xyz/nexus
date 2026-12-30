import { isShape, type Move, type PartEdit, type Shape } from './markup'

// What a canvas says about changes a person made on it (`{nexusDesign: 1, …}`, the pages host's own words). The page is
// not trusted: a message that is not whole counts for nothing.

/** One step, for a canvas that is one with the draft. */
export interface LiveChange {
  type: 'change'
  seq: number
  parts: { at: number; tag: string; text?: string; shape?: Partial<Shape> }[]
  tweaks: Record<string, string>
}
export type FromCanvas =
  | LiveChange
  /** All that changed since it loaded. */
  | { type: 'edits'; parts: PartEdit[]; moves: Move[] }
  | { type: 'tweaks'; tweaks: Record<string, string> }

const MOST = { parts: 200, text: 10_000, tweaks: 40, value: 200 }
const record = (value: unknown) => (typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined)
const isPlace = (value: unknown): value is number => Number.isInteger(value) && (value as number) >= 0 && (value as number) < 2 ** 31
const isText = (value: unknown): value is string => typeof value === 'string' && value.length <= MOST.text
const isTag = (value: unknown): value is string => typeof value === 'string' && /^[a-z][a-z0-9:-]{0,40}$/.test(value)

function shapeOf(value: unknown): Partial<Shape> | undefined {
  const all = Object.entries(record(value) ?? {}).filter((one): one is [string, string] => typeof one[1] === 'string' && isShape(...(one as [string, string])))
  return all.length ? Object.fromEntries(all) : undefined
}
function tweaksOf(value: unknown): Record<string, string> | undefined {
  const all = Object.entries(record(value) ?? {})
  if (all.length > MOST.tweaks) return undefined
  return Object.fromEntries(all.filter((one): one is [string, string] => /^--[A-Za-z0-9_-]{1,64}$/.test(one[0]) && typeof one[1] === 'string' && one[1].length <= MOST.value))
}

export function fromCanvas(data: unknown): FromCanvas | undefined {
  const said = record(data)
  if (said?.nexusDesign !== 1) return undefined
  if (said.type === 'tweaks') {
    const tweaks = record(said.values) && tweaksOf(said.values)
    return tweaks && { type: 'tweaks', tweaks }
  }
  if (said.type === 'change') {
    const [parts, tweaks] = [said.parts, tweaksOf(said.tweaks)]
    if (!isPlace(said.seq) || !Array.isArray(parts) || parts.length > MOST.parts || !tweaks) return undefined
    const all = parts.map((part: unknown): LiveChange['parts'][number] | undefined => {
      const { at, tag, text, shape } = record(part) ?? {}
      return isPlace(at) && isTag(tag) && (text === undefined || isText(text)) ? { at, tag, ...(text !== undefined && { text }), ...(shapeOf(shape) && { shape: shapeOf(shape) }) } : undefined
    })
    return all.every((one) => one !== undefined) ? { type: 'change', seq: said.seq, parts: all, tweaks } : undefined
  }
  if (said.type !== 'edits' || !Array.isArray(said.edits) || said.edits.length > MOST.parts) return undefined
  const parts: PartEdit[] = []
  const moves: Move[] = []
  for (const edit of said.edits as unknown[]) {
    const { kind, at, before, tag, text, style } = record(edit) ?? {}
    if (!isPlace(at)) continue
    if (kind === 'moveSlide') {
      if (before === null || isPlace(before)) moves.push({ slide: at, before })
      continue
    }
    const { from, to } = record(text) ?? {}
    if (kind !== undefined || !isTag(tag) || (text !== undefined && !(isText(from) && isText(to)))) continue
    parts.push({ at, tag, ...(isText(from) && isText(to) && { text: { from, to } }), ...(shapeOf(style) && { shape: shapeOf(style) }) })
  }
  return { type: 'edits', parts, moves }
}
