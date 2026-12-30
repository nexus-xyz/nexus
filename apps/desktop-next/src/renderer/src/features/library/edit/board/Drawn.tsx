import { memo, type ReactNode } from 'react'
import { wash } from '../../Art'
import { type Box, type Color, inLayers, type Point, type Shape, type Shapes, shapeAt, type Size } from './board'
import { boxOf, halfway, LETTERS, LINE, lineOf, linesOf, middleOf, PADDING, pointsOf, WIDE } from './places'

// The shapes of a whiteboard, drawn to the measures of the pages host: a board looks the same while it is edited.

export const HUES: Record<Color, string> = {
  ink: 'var(--color-foreground)',
  gray: 'var(--color-faint)',
  ice: 'var(--color-note-ice)',
  apricot: 'var(--color-note-apricot)',
  mint: 'var(--color-note-mint)',
  iris: 'var(--color-note-iris)',
  orchid: 'var(--color-note-orchid)',
  red: 'var(--color-failed)',
}
/** The colour of a line. The notes' colours are too light for one on a light page. */
export const lineIn = (color: Color) => (color === 'ink' || color === 'gray' || color === 'red' ? HUES[color] : wash(HUES[color], 72, 'var(--color-foreground)'))
const WIDTH: Record<Size, number> = { s: 1.5, m: 2, l: 3, xl: 4 }
export const PEN: Record<Size, number> = { s: 2, m: 4, l: 6, xl: 10 }

const fillOf = ({ fill = 'tint', color }: Shape) => (fill === 'none' ? 'none' : fill === 'solid' ? lineIn(color) : wash(HUES[color], 16, 'var(--color-background)'))
/** The room for the words of a shape. */
export const wordsBox = (shape: Shape): Box => {
  const { x, y, w, h } = boxOf(shape)
  if (shape.type === 'diamond') return { x: x + w / 4, y: y + h / 4, w: w / 2, h: h / 2 }
  const inset = shape.type === 'text' ? 0 : PADDING
  return { x: x + inset, y: y + inset, w: Math.max(1, w - inset * 2), h: Math.max(1, h - inset * 2) }
}
export const isCentred = ({ type }: Shape) => type === 'rect' || type === 'ellipse' || type === 'diamond'

function Lines({ lines, x, top, letters, centred, fill }: { lines: readonly string[]; x: number; top: number; letters: number; centred: boolean; fill: string }) {
  return (
    <text x={x} fontSize={letters} textAnchor={centred ? 'middle' : 'start'} fill={fill} className="whitespace-pre">
      {lines.map((line, n) => (
        <tspan key={n} x={x} y={top + n * letters * LINE + letters * 0.95}>
          {line || ' '}
        </tspan>
      ))}
    </text>
  )
}
function Words({ shape }: { shape: Shape }) {
  if (!shape.text) return null
  const box = wordsBox(shape)
  const letters = LETTERS[shape.size ?? 'm']
  const lines = linesOf(shape.text, box.w, letters)
  const centred = isCentred(shape)
  const fill = shape.type === 'text' ? lineIn(shape.color) : centred && shape.fill === 'solid' ? 'var(--color-background)' : 'var(--color-foreground)'
  return <Lines lines={lines} x={centred ? box.x + box.w / 2 : box.x} top={centred ? box.y + (box.h - lines.length * letters * LINE) / 2 : box.y} letters={letters} centred={centred} fill={fill} />
}

/** A round line through where the pen was. */
export function penPath(points: readonly Point[]): string {
  const [first, ...rest] = points
  if (!first) return ''
  const last = rest.at(-1)
  if (!last) return `M${first.x} ${first.y}h0.01`
  const bends = rest.slice(0, -1).map((at, n) => `Q${at.x} ${at.y} ${(at.x + rest[n + 1]!.x) / 2} ${(at.y + rest[n + 1]!.y) / 2}`)
  return `M${first.x} ${first.y}${bends.join('')}L${last.x} ${last.y}`
}
function headPath(tip: Point, from: Point, long: number): string {
  const way = Math.atan2(tip.y - from.y, tip.x - from.x)
  const [a, b] = [-1, 1].map((side) => `${tip.x - long * Math.cos(way + (side * Math.PI) / 7)} ${tip.y - long * Math.sin(way + (side * Math.PI) / 7)}`)
  return `M${a}L${tip.x} ${tip.y}L${b}Z`
}
/** A clear wide line under a thin one: it is easier to press. */
const REACH = { fill: 'none', stroke: 'transparent', strokeWidth: 14 }

function Connector({ shape, on, bare }: { shape: Shape; on: Shapes; bare: boolean }) {
  const line = lineOf(shape, on)
  if (line.length < 2) return null
  const { size = 'm', arrows = 'end', text } = shape
  const [width, stroke] = [WIDTH[size], lineIn(shape.color)]
  const points = line.map(({ x, y }) => `${x},${y}`).join(' ')
  const letters = LETTERS[size === 'm' ? 's' : size]
  const lines = text && !bare ? linesOf(text, 200, letters) : []
  const middle = halfway(line)
  const [w, h] = [Math.min(200, Math.max(0, ...lines.map((one) => [...one].length)) * letters * WIDE) + 12, lines.length * letters * LINE + 6]
  const heads = [arrows !== 'start' && arrows !== 'none' && headPath(line.at(-1)!, line.at(-2)!, 8 + width * 2.5), (arrows === 'start' || arrows === 'both') && headPath(line[0]!, line[1]!, 8 + width * 2.5)]
  return (
    <>
      <polyline points={points} {...REACH} />
      <polyline points={points} fill="none" stroke={stroke} strokeWidth={width} strokeLinecap="round" strokeLinejoin="round" />
      {heads.map((path, n) => path && <path key={n} d={path} fill={stroke} stroke={stroke} strokeLinejoin="round" />)}
      {lines.length > 0 && (
        <>
          <rect x={middle.x - w / 2} y={middle.y - h / 2} width={w} height={h} rx={3} className="fill-background" />
          <Lines lines={lines} x={middle.x} top={middle.y - h / 2 + 3} letters={letters} centred fill="var(--color-foreground)" />
        </>
      )}
    </>
  )
}
function Body({ shape, bare }: { shape: Shape; bare: boolean }): ReactNode {
  const { x, y, w, h } = boxOf(shape)
  const { x: cx, y: cy } = middleOf({ x, y, w, h })
  const outline = { fill: fillOf(shape), stroke: lineIn(shape.color), strokeWidth: WIDTH[shape.size ?? 'm'], strokeLinejoin: 'round' as const }
  switch (shape.type) {
    case 'rect':
      return <rect x={x} y={y} width={w} height={h} rx={6} {...outline} />
    case 'ellipse':
      return <ellipse cx={cx} cy={cy} rx={w / 2} ry={h / 2} {...outline} />
    case 'diamond':
      return <path d={`M${cx} ${y}L${x + w} ${cy}L${cx} ${y + h}L${x} ${cy}Z`} {...outline} />
    case 'sticky':
      return <rect x={x} y={y} width={w} height={h} rx={3} fill={wash(HUES[shape.color], 34, 'var(--color-background)')} />
    case 'frame':
      return (
        <>
          <rect x={x} y={y} width={w} height={h} rx={4} className="fill-tray stroke-border" />
          {!bare && (
            <text x={x} y={y - 10} fontSize={14} className="fill-muted-foreground font-medium">
              {shape.text || 'Frame'}
            </text>
          )}
        </>
      )
    case 'stroke': {
      const d = penPath(pointsOf(shape))
      return (
        <>
          <path d={d} {...REACH} />
          <path d={d} fill="none" stroke={lineIn(shape.color)} strokeWidth={PEN[shape.size ?? 'm']} strokeLinecap="round" strokeLinejoin="round" />
        </>
      )
    }
    default:
      return <rect x={x} y={y} width={w} height={h} fill="transparent" />
  }
}
/** `a` and `b`: what a connector is on. `bare`: its words are being written over it. */
const Drawing = memo(function Drawing({ id, shape, a, b, bare }: { id: string; shape: Shape; a?: Shape; b?: Shape; bare: boolean }) {
  const { from, to, rotation } = shape
  if (shape.type === 'connector') {
    const on = { ...(a && from && 'shape' in from && { [from.shape]: a }), ...(b && to && 'shape' in to && { [to.shape]: b }) }
    return (
      <g data-shape={id}>
        <Connector shape={shape} on={on} bare={bare} />
      </g>
    )
  }
  const { x, y } = middleOf(boxOf(shape))
  return (
    <g data-shape={id} transform={rotation ? `rotate(${rotation} ${x} ${y})` : undefined}>
      <Body shape={shape} bare={bare} />
      {!bare && shape.type !== 'frame' && <Words shape={shape} />}
    </g>
  )
})

/** All shapes, the lowest first. Only those that changed are drawn again. */
export const Drawn = memo(function Drawn({ shapes, writing }: { shapes: Shapes; writing?: string }) {
  return inLayers(shapes).map(([id, shape]) => <Drawing key={id} id={id} shape={shape} a={shape.from && 'shape' in shape.from ? shapeAt(shapes, shape.from.shape) : undefined} b={shape.to && 'shape' in shape.to ? shapeAt(shapes, shape.to.shape) : undefined} bare={id === writing} />)
})
