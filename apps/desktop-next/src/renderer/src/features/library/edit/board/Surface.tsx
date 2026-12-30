import { type KeyboardEvent, type PointerEvent, type ReactNode, useEffect, useRef, useSyncExternalStore } from 'react'
import { cn } from '@/lib/cn'
import { type Box, MOST_LETTERS, type Point, shapeAt } from './board'
import { Drawn, isCentred, lineIn, PEN, penPath, wordsBox } from './Drawn'
import { boxFrom, GRIPS, holdAt } from './moves'
import { boxOf, halfway, heightOf, LETTERS, LINE, lineOf, middleOf, roomOf, roomOfAll } from './places'
import { colorOf, type Press, type State, type Whiteboard } from './whiteboard'

// A whiteboard under the hand: the shapes, what is selected, the others' pointers, and the words that are written.
// What a press does is in whiteboard.ts.

/** The grid's dots, in units of the board. Far away every fourth is left. */
const GRID = 24
/** More than this are shown by the one box around them. */
const EACH = 200
const GRIP = 8
/** How far over a shape its turning handle is, in pixels. */
const TURN = 24

const pressOf = (event: PointerEvent<SVGSVGElement>): Press => {
  const box = event.currentTarget.getBoundingClientRect()
  const under = event.target as Element
  return {
    x: event.clientX - box.x,
    y: event.clientY - box.y,
    on: under.closest<SVGElement>('[data-shape]')?.dataset.shape,
    grip: under.closest<SVGElement>('[data-grip]')?.dataset.grip,
    button: event.button,
    shift: event.shiftKey,
    alt: event.altKey,
    ...(event.pointerType === 'touch' && { finger: event.pointerId }),
  }
}
const CURSOR = { nw: 'cursor-nwse-resize', se: 'cursor-nwse-resize', ne: 'cursor-nesw-resize', sw: 'cursor-nesw-resize', n: 'cursor-ns-resize', s: 'cursor-ns-resize', e: 'cursor-ew-resize', w: 'cursor-ew-resize' }

function Outline({ box, turn, className, ...rest }: { box: Box; turn?: number; className?: string; stroke?: string }) {
  const { x, y } = middleOf(box)
  return <rect x={box.x} y={box.y} width={box.w} height={box.h} transform={turn ? `rotate(${turn} ${x} ${y})` : undefined} fill="none" vectorEffect="non-scaling-stroke" className={className} {...rest} />
}

/** What is selected, with the handles to change it. */
function Selected({ state: { shapes, selected, camera, doing } }: { state: State }) {
  const all = roomOfAll(shapes, selected)
  if (!selected.length || !all) return null
  const one = selected.length === 1 ? shapeAt(shapes, selected[0]) : undefined
  const px = 1 / camera.zoom
  const still = !doing || doing.is === 'pick'
  if (one?.type === 'connector') {
    const line = lineOf(one, shapes)
    return [line[0], line.at(-1)].map((at, n) => at && <circle key={n} data-grip={n ? 'to' : 'from'} cx={at.x} cy={at.y} r={5 * px} vectorEffect="non-scaling-stroke" strokeWidth={1.5} className="cursor-pointer fill-background stroke-info" />)
  }
  const turned = one?.rotation
  const box = one ? boxOf(one) : all
  const { x, y } = middleOf(box)
  const grip = GRIP * px
  return (
    <g transform={turned ? `rotate(${turned} ${x} ${y})` : undefined}>
      {!one && selected.length <= EACH && selected.map((id) => ((room) => room && <Outline key={id} box={room} className="pointer-events-none stroke-info opacity-50" />)(shapes[id] && roomOf(shapes[id], shapes)))}
      <Outline box={box} className="pointer-events-none stroke-info" />
      {still && one && one.type !== 'frame' && one.type !== 'stroke' && (
        <>
          <line x1={x} x2={x} y1={box.y} y2={box.y - TURN * px} vectorEffect="non-scaling-stroke" className="pointer-events-none stroke-info" />
          <circle data-grip="turn" cx={x} cy={box.y - TURN * px} r={5 * px} vectorEffect="non-scaling-stroke" className="cursor-grab fill-background stroke-info" />
        </>
      )}
      {still &&
        GRIPS.map((at) => {
          const left = box.x + (at.includes('w') ? 0 : at.includes('e') ? box.w : box.w / 2)
          const top = box.y + (at.includes('n') ? 0 : at.includes('s') ? box.h : box.h / 2)
          return (
            <g key={at} data-grip={at} className={CURSOR[at]}>
              {/* A finger is wider than the handle. */}
              <rect x={left - grip} y={top - grip} width={grip * 2} height={grip * 2} fill="transparent" />
              <rect x={left - grip / 2} y={top - grip / 2} width={grip} height={grip} rx={2 * px} vectorEffect="non-scaling-stroke" className="fill-background stroke-info" />
            </g>
          )
        })}
    </g>
  )
}

/** What the hand is making or choosing now. */
function Doing({ state: { doing, shapes, tool, camera } }: { state: State }) {
  if (!doing) return null
  const hold = (at: Point, not?: string) => ((id) => (id ? <Outline box={roomOf(shapes[id]!, shapes)!} className="stroke-info stroke-2" /> : null))(holdAt(shapes, at, [not]))
  const color = lineIn(colorOf(tool))
  switch (doing.is) {
    case 'pick': {
      const { x, y, w, h } = boxFrom(doing.from, doing.to)
      return <rect x={x} y={y} width={w} height={h} vectorEffect="non-scaling-stroke" className="fill-hover stroke-info" />
    }
    case 'make':
      return <Outline box={boxFrom(doing.from, doing.to, doing.square, doing.middle)} stroke={color} />
    case 'draw':
      return <path d={penPath(doing.points)} fill="none" stroke={color} strokeWidth={PEN.m} strokeLinecap="round" strokeLinejoin="round" />
    case 'connect': {
      const line = lineOf({ type: 'connector', color: 'ink', z: '', from: doing.from, to: doing.to }, shapes)
      return (
        <>
          {hold(doing.to, 'shape' in doing.from ? doing.from.shape : undefined)}
          {line.length > 1 && <line x1={line[0]!.x} y1={line[0]!.y} x2={line[1]!.x} y2={line[1]!.y} stroke={color} strokeWidth={2 / camera.zoom} strokeLinecap="round" />}
        </>
      )
    }
    case 'end': {
      const end = shapes[doing.id]?.[doing.end]
      return end && 'shape' in end && shapes[end.shape] ? <Outline box={roomOf(shapes[end.shape]!, shapes)!} className="stroke-info stroke-2" /> : null
    }
    default:
      return null
  }
}

/** The words of a shape, over it, in the size they are drawn. */
function Writing({ board, state: { shapes, writing, camera } }: { board: Whiteboard; state: State }) {
  const fieldRef = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    fieldRef.current?.focus({ preventScroll: true })
    fieldRef.current?.select()
  }, [writing])
  const shape = shapeAt(shapes, writing)
  if (!shape) return null
  const { text = '', size = 'm' } = shape
  const small = shape.type === 'connector' && size === 'm'
  const letters = shape.type === 'frame' ? 14 : LETTERS[small ? 's' : size]
  const middle = shape.type === 'connector' ? halfway(lineOf(shape, shapes)) : undefined
  const box = middle ? { x: middle.x - 100, y: middle.y - (letters * LINE) / 2, w: 200, h: letters * LINE } : shape.type === 'frame' ? { ...boxOf(shape), y: boxOf(shape).y - 26, h: 20 } : wordsBox(shape)
  const centred = isCentred(shape) || !!middle
  const high = heightOf(text, box.w, small ? 's' : size)
  const top = centred ? box.y + (box.h - high) / 2 : box.y
  const { zoom } = camera
  const turnAt = middleOf(boxOf(shape))
  return (
    <textarea
      ref={fieldRef}
      aria-label="Text"
      value={text}
      maxLength={MOST_LETTERS}
      placeholder={shape.type === 'text' ? 'Text' : undefined}
      onChange={(event) => board.typed(shape.type === 'frame' ? event.target.value.replace(/\n/g, ' ') : event.target.value)}
      onKeyDown={(event) => {
        event.stopPropagation()
        if (event.nativeEvent.isComposing || (event.key !== 'Escape' && !(event.key === 'Enter' && (event.metaKey || event.ctrlKey || shape.type === 'frame')))) return
        event.preventDefault()
        board.written()
        fieldRef.current?.closest<HTMLElement>('[role=application]')?.focus({ preventScroll: true })
      }}
      onBlur={() => board.state.writing === writing && board.written()}
      className={cn('absolute m-0 resize-none overflow-hidden border-0 bg-transparent p-0 whitespace-pre-wrap outline-none placeholder:text-faint', centred && 'text-center', !!middle && 'bg-background')}
      style={{
        left: (box.x - camera.x) * zoom,
        top: (top - camera.y) * zoom,
        width: box.w * zoom,
        height: Math.max(high, letters * LINE) * zoom + 2,
        fontSize: letters * zoom,
        lineHeight: LINE,
        color: shape.type === 'text' ? lineIn(shape.color) : isCentred(shape) && shape.fill === 'solid' ? 'var(--color-background)' : 'var(--color-foreground)',
        ...(shape.rotation && { rotate: `${shape.rotation}deg`, transformOrigin: `${(turnAt.x - box.x) * zoom}px ${(turnAt.y - top) * zoom}px` }),
      }}
    />
  )
}

/** Where the others point, each with their name. */
function Pointers({ state: { peers, camera } }: { state: State }) {
  return (
    <div className="pointer-events-none absolute top-0 left-0" style={{ translate: `${-camera.x * camera.zoom}px ${-camera.y * camera.zoom}px` }}>
      {peers.map(
        ({ id, at, name, color }) =>
          at && (
            <div key={id} data-peer={name} className="absolute slide-mark" style={{ translate: `${at.x * camera.zoom}px ${at.y * camera.zoom}px` }}>
              <svg aria-hidden width={16} height={16} viewBox="0 0 16 16" className="stroke-background" fill={color}>
                <path d="M1 1l5 13 2.2-5.6L14 6z" strokeLinejoin="round" />
              </svg>
              <span className="absolute top-3.5 left-3 max-w-40 truncate rounded-xs px-1.5 py-0.5 text-xs font-medium text-note-ink" style={{ backgroundColor: color }}>
                {name}
              </span>
            </div>
          ),
      )}
    </div>
  )
}

const cursorOf = (board: Whiteboard, { doing, tool }: State) => {
  if (doing?.is === 'pan') return 'cursor-grabbing'
  if (board.holdsBoard) return 'cursor-grab'
  return tool === 'select' ? '' : 'cursor-crosshair'
}

export function Surface({ board, children }: { board: Whiteboard; children: ReactNode }) {
  const state = useSyncExternalStore(board.subscribe, () => board.state)
  const { camera, shapes, writing, peers } = state
  const boxRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const box = boxRef.current!
    const sizes = new ResizeObserver(([entry]) => board.sized(entry!.contentRect.width, entry!.contentRect.height))
    sizes.observe(box)
    // React listens to the wheel in a way that cannot stop the browser's own zoom.
    const wheel = (event: WheelEvent) => {
      event.preventDefault()
      const { x, y } = box.getBoundingClientRect()
      const step = event.deltaMode === 1 ? 20 : 1
      if (event.ctrlKey || event.metaKey) return board.zoom(Math.exp(-Math.max(-60, Math.min(60, event.deltaY * step)) * 0.01), { x: event.clientX - x, y: event.clientY - y })
      const sideways = event.shiftKey && !event.deltaX
      board.pan((sideways ? event.deltaY : event.deltaX) * step, sideways ? 0 : event.deltaY * step)
    }
    box.addEventListener('wheel', wheel, { passive: false })
    const clip = (event: ClipboardEvent) => {
      if (!box.contains(document.activeElement) || document.activeElement instanceof HTMLTextAreaElement) return
      event.preventDefault()
      if (event.type === 'paste') return board.paste(event.clipboardData?.getData('text/plain') ?? '')
      if (!board.state.selected.length) return
      event.clipboardData?.setData('text/plain', board.copy())
      if (event.type === 'cut') board.remove()
    }
    const all = ['copy', 'cut', 'paste'] as const
    all.forEach((name) => document.addEventListener(name, clip))
    box.focus({ preventScroll: true })
    return () => {
      sizes.disconnect()
      box.removeEventListener('wheel', wheel)
      all.forEach((name) => document.removeEventListener(name, clip))
    }
  }, [board])
  const key = (event: KeyboardEvent<HTMLDivElement>) => {
    // A menu that a bar opened is under it for React, and not on the page.
    if (event.nativeEvent.isComposing || !event.currentTarget.contains(event.target as Node)) return
    const onButton = event.target !== event.currentTarget
    if (onButton && (['Enter', ' ', 'Tab'].includes(event.key) || event.key.startsWith('Arrow'))) return
    if (event.key === ' ') return (event.preventDefault(), board.space(true))
    if (board.key({ key: event.key, code: event.code, mod: event.metaKey || event.ctrlKey, shift: event.shiftKey, alt: event.altKey })) event.preventDefault()
  }
  const dots = GRID * camera.zoom * (camera.zoom < 0.5 ? 4 : 1)
  const press = (does: (press: Press) => void) => (event: PointerEvent<SVGSVGElement>) => does(pressOf(event))
  return (
    <div
      ref={boxRef}
      role="application"
      aria-label="Whiteboard"
      tabIndex={0}
      onKeyDown={key}
      onKeyUp={(event) => event.key === ' ' && board.space(false)}
      onBlur={() => board.space(false)}
      className="@container relative size-full touch-none overflow-hidden bg-background outline-none select-none"
    >
      <svg
        className={cn('absolute inset-0 size-full', cursorOf(board, state))}
        style={{ backgroundImage: 'radial-gradient(var(--color-ring-control) 1px, transparent 1.2px)', backgroundSize: `${dots}px ${dots}px`, backgroundPosition: `${-camera.x * camera.zoom - dots / 2}px ${-camera.y * camera.zoom - dots / 2}px` }}
        onPointerDown={(event) => {
          // The focus goes to the board, also from the words that were written.
          event.preventDefault()
          boxRef.current?.focus({ preventScroll: true })
          event.currentTarget.setPointerCapture(event.pointerId)
          board.down(pressOf(event))
        }}
        onPointerMove={press((at) => board.move(at))}
        onPointerUp={press((at) => board.up(at))}
        onPointerCancel={press((at) => board.lost(at))}
        onPointerLeave={() => board.away()}
      >
        <g transform={`scale(${camera.zoom}) translate(${-camera.x} ${-camera.y})`}>
          <Drawn shapes={shapes} writing={writing} />
          {peers.map(({ id, color, selected }) => selected.map((one) => ((room) => room && <Outline key={`${id} ${one}`} box={room} stroke={color} className="pointer-events-none stroke-2" />)(shapes[one] && roomOf(shapes[one], shapes))))}
          <g className="pointer-events-auto">{!writing && <Selected state={state} />}</g>
          <g className="pointer-events-none">
            <Doing state={state} />
          </g>
        </g>
      </svg>
      {writing && <Writing key={writing} board={board} state={state} />}
      <Pointers state={state} />
      {children}
    </div>
  )
}
