// A whiteboard as Gateway keeps it and the pages host draws it, to the least that a check needs.

type Fields = Record<string, unknown>
interface Shape extends Fields {
  type: string
  x?: number
  y?: number
  w?: number
  h?: number
  text?: string
}

const inOrder = (value: unknown): unknown => {
  if (typeof value === 'number') return Math.round(value * 100) / 100
  if (Array.isArray(value)) return value.map(inOrder)
  if (typeof value !== 'object' || !value) return value
  return Object.fromEntries(Object.entries(value).sort(([a], [b]) => (a < b ? -1 : 1)).map(([key, one]) => [key, inOrder(one)]))
}
/** The one way to write a board down: Gateway stores this, whatever it was sent. */
export function boardText(board: { shapes: Fields; layout?: unknown }): string {
  const lines = Object.keys(board.shapes).sort().map((id) => `    ${JSON.stringify(id)}: ${JSON.stringify(inOrder(board.shapes[id]))}`)
  return `{\n  "kind": "board",\n${board.layout === undefined ? '' : `  "layout": ${JSON.stringify(inOrder(board.layout))},\n`}  "shapes": ${lines.length ? `{\n${lines.join(',\n')}\n  }` : '{}'},\n  "version": 1\n}\n`
}
/** Why Gateway would not take it as it is. */
export function boardProblem(text: string): string | undefined {
  try {
    const board = JSON.parse(text) as { kind?: unknown; version?: unknown; shapes: Record<string, Shape & { from?: { shape?: string }; to?: { shape?: string }; parent?: string }> }
    if (board.kind !== 'board' || board.version !== 1) return 'This is no board.'
    for (const [id, { from, to, parent }] of Object.entries(board.shapes)) for (const one of [from?.shape, to?.shape, parent]) if (one !== undefined && !board.shapes[one]) return `${id} is tied to ${one}, which is not there.`
    return boardText(board) === text ? undefined : 'The app writes this board in another way than Gateway.'
  } catch {
    return 'This is no board.'
  }
}

const FILL: Record<string, string> = { ink: '#fff', gray: '#f2f2f3', ice: '#e8f7fd', apricot: '#fdf1e7', mint: '#e9f9f3', iris: '#f0f2ff', orchid: '#faf2fc', red: '#fce8e8' }
export function boardPage(text: string): string {
  const all = Object.entries((JSON.parse(text) as { shapes: Record<string, Shape & { color: string; from?: { shape?: string } & Partial<Record<'x' | 'y', number>>; to?: { shape?: string } & Partial<Record<'x' | 'y', number>> }> }).shapes)
  const middle = (end?: { shape?: string; x?: number; y?: number }) => {
    const on = all.find(([id]) => id === end?.shape)?.[1]
    return on ? [on.x! + on.w! / 2, on.y! + on.h! / 2] : [end?.x ?? 0, end?.y ?? 0]
  }
  const boxes = all.filter(([, { x }]) => x !== undefined).map(([, one]) => one as Required<Shape>)
  const [left, top] = [Math.min(0, ...boxes.map(({ x }) => x)) - 40, Math.min(0, ...boxes.map(({ y }) => y)) - 40]
  const [right, bottom] = [Math.max(400, ...boxes.map(({ x, w }) => x + w)) + 40, Math.max(300, ...boxes.map(({ y, h }) => y + h)) + 40]
  const lines = all.filter(([, { type }]) => type === 'connector').map(([, { from, to }]) => (([a, b, c, d]) => `<line x1="${a}" y1="${b}" x2="${c}" y2="${d}" stroke="#888" stroke-width="2"/>`)([...middle(from), ...middle(to)]))
  const drawn = all.filter(([, { type }]) => type !== 'connector').map(([id, one]) => `<g data-id="${id}"><rect x="${one.x}" y="${one.y}" width="${one.w}" height="${one.h}" rx="6" fill="${one.type === 'text' ? 'none' : FILL[one.color]}" stroke="${one.type === 'text' ? 'none' : '#999'}"/><text x="${one.x! + 12}" y="${one.y! + 28}" font-size="16">${(one.text ?? '').replaceAll('<', '&lt;')}</text></g>`)
  return `<svg viewBox="${left} ${top} ${right - left} ${bottom - top}" style="width:100%;height:90vh">${lines.join('')}${drawn.join('')}</svg>`
}
