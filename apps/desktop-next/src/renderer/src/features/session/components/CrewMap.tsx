import { type KeyboardEvent, type PointerEvent, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Minus, Plus } from 'lucide-react'
import { cn } from '@/lib/cn'
import { isPhone } from '@/models/settings'
import { Button, IconButton, SearchField } from '@/ui'
import type { AgentNode } from '../crewTree'
import { type Hue, hueOf, RAIL } from '../hues'
import { stateWord } from './AgentStatus'

export const DOT: Record<AgentNode['state'], string> = { running: 'bg-working', needs: 'bg-waiting', completed: 'bg-faint', failed: 'bg-destructive', stopped: 'bg-faint' }

const W = 196
const H = 48
const GAP_X = 40
const GAP_Y = 12
const PAD = 12

/** Move just enough to show the selected card. Keep its start visible if the card is wider than the view. */
function reveal(start: number, size: number, room: number) {
  const last = Math.max(PAD, room - size - PAD)
  return Math.min(last, Math.max(PAD, start)) - start
}
/** Above this many, a finished branch is one card until it is opened. */
const MANY = 24
const done = (node: AgentNode): boolean => node.state === 'completed' && node.children.every(done)
const count = (node: AgentNode): number => node.children.reduce((n, child) => n + 1 + count(child), 0)

interface Placed {
  node: AgentNode
  x: number
  y: number
  parent?: Placed
  /** How many finished ones below it are folded into it. */
  folded: number
}

function place(root: AgentNode, opened: ReadonlySet<string>): Placed[] {
  const fold = count(root) > MANY
  const placed: Placed[] = []
  let leaf = 0
  const walk = (node: AgentNode, depth: number, parent?: Placed): Placed => {
    const folded = fold && depth > 0 && node.children.length > 0 && done(node) && !opened.has(node.id) ? count(node) : 0
    const one: Placed = { node, x: depth * (W + GAP_X), y: 0, parent, folded }
    placed.push(one)
    const below = folded ? [] : node.children.map((child) => walk(child, depth + 1, one))
    one.y = below.length ? (below[0]!.y + below.at(-1)!.y) / 2 : leaf++ * (H + GAP_Y)
    return one
  }
  walk(root, 0)
  return placed
}

/** The agents as a map to pan and zoom. */
export function CrewMap({ root, hues, selected, onSelect, onOpen }: { root: AgentNode; hues: ReadonlyMap<string, Hue>; selected?: string; onSelect(id: string): void; onOpen(id: string): void }) {
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set())
  const [find, setFind] = useState('')
  const placed = useMemo(() => place(root, opened), [root, opened])
  const width = Math.max(...placed.map((one) => one.x)) + W
  const height = Math.max(...placed.map((one) => one.y)) + H
  const view = useRef<HTMLDivElement>(null)
  const [zoom, setZoom] = useState(1)
  const [pan, setPan] = useState({ x: 16, y: 16 })
  const fit = () => {
    const box = view.current!
    const scale = Math.min(1, (box.clientWidth - 2 * PAD) / width, (box.clientHeight - 2 * PAD) / height)
    setZoom(Math.max(0.3, scale))
    setPan({ x: PAD, y: Math.max(PAD, (box.clientHeight - height * scale) / 2) })
  }
  useLayoutEffect(fit, [width, height])
  const drag = useRef<{ x: number; y: number }>(null)
  const down = (event: PointerEvent) => {
    if ((event.target as Element).closest('button')) return
    drag.current = { x: event.clientX - pan.x, y: event.clientY - pan.y }
    event.currentTarget.setPointerCapture(event.pointerId)
  }
  const move = (event: PointerEvent) => drag.current && setPan({ x: event.clientX - drag.current.x, y: event.clientY - drag.current.y })
  const scale = (by: number) => setZoom((z) => Math.min(2, Math.max(0.3, Math.round((z + by) * 10) / 10)))

  const words = find.trim().toLowerCase()
  const matches = (node: AgentNode, folded: boolean): boolean =>
    !words || [node.name, node.agent, node.role, node.model].some((text) => text?.toLowerCase().includes(words)) || (folded && node.children.some((child) => matches(child, true)))
  const at = Math.max(0, placed.findIndex(({ node }) => node.id === selected))
  const press = (event: KeyboardEvent) => {
    if (event.target instanceof HTMLInputElement) return
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key]
    const to = step ? placed[Math.min(placed.length - 1, Math.max(0, at + step))] : event.key === 'Home' ? placed[0] : event.key === 'End' ? placed.at(-1) : undefined
    const box = view.current
    if (!to || !box) return
    onSelect(to.node.id)
    box.querySelector<HTMLElement>(`[data-node="${CSS.escape(to.node.id)}"]`)?.focus({ preventScroll: true })
    // Tab can scroll the viewport independently of the map's pan.
    const x = pan.x - box.scrollLeft
    const y = pan.y - box.scrollTop
    box.scrollTo(0, 0)
    setPan({ x: x + reveal(x + to.x * zoom, W * zoom, box.clientWidth), y: y + reveal(y + to.y * zoom, H * zoom, box.clientHeight) })
    event.preventDefault()
    event.stopPropagation()
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1.5" onKeyDown={press}>
      <div className="flex items-center gap-1">
        <SearchField aria-label="Find an agent, role or model" placeholder="Find an agent, role or model" value={find} onChange={(e) => setFind(e.target.value)} className="h-7 min-w-0 flex-1" />
        <IconButton size="sm" icon={Minus} label="Zoom out" onClick={() => scale(-0.1)} />
        <span className="w-10 text-center text-xs text-muted-foreground tabular-nums">{Math.round(zoom * 100)}%</span>
        <IconButton size="sm" icon={Plus} label="Zoom in" onClick={() => scale(0.1)} />
        <Button size="sm" variant="ghost" onClick={fit}>
          Fit
        </Button>
      </div>
      <div
        ref={view}
        role="group"
        aria-label="Map of the agents"
        className="relative min-h-0 flex-1 cursor-grab touch-none overflow-hidden rounded-md bg-well active:cursor-grabbing"
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={() => (drag.current = null)}
        onWheel={(e) => (e.ctrlKey || e.metaKey ? scale(e.deltaY > 0 ? -0.1 : 0.1) : setPan((p) => ({ x: p.x - e.deltaX, y: p.y - e.deltaY })))}
      >
        <div className="absolute origin-top-left" style={{ width, height, transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})` }}>
          <svg aria-hidden width={width} height={height} className="absolute inset-0 overflow-visible">
            {placed.map(
              ({ node, x, y, parent }) =>
                parent && <path key={node.id} d={`M ${parent.x + W} ${parent.y + H / 2} C ${x - GAP_X / 2} ${parent.y + H / 2}, ${x - GAP_X / 2} ${y + H / 2}, ${x} ${y + H / 2}`} className="fill-none stroke-border" />,
            )}
          </svg>
          {placed.map(({ node, x, y, folded }, i) => (
            <button
              key={node.id}
              type="button"
              data-node={node.id}
              tabIndex={i === at ? 0 : -1}
              aria-pressed={node.id === selected}
              onClick={() => (folded ? setOpened(new Set([...opened, node.id])) : onOpen(node.id))}
              className={cn('focus-ring absolute flex items-center gap-2.5 rounded-md bg-card px-2.5 text-left ring-1 ring-ring-panel', node.id === selected && 'ring-2 ring-grip', !matches(node, folded > 0) && 'opacity-30')}
              style={{ left: x, top: y, width: W, height: H }}
            >
              {/* Its colour, as in the list: inside the card, so the card's edge stays one line. */}
              <span aria-hidden className={cn('h-7 w-1 shrink-0 rounded-full', RAIL[hueOf(hues, node.id)])} />
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="flex w-full items-center gap-2 text-sm text-foreground">
                  <span className={cn('size-2 shrink-0 rounded-full', DOT[node.state])} />
                  <span className="truncate">{folded ? `${folded} finished` : node.name}</span>
                </span>
                <span className="truncate pl-4 text-xs text-muted-foreground">{folded ? `${isPhone() ? 'Tap' : 'Click'} to expand` : [stateWord(node), !!node.steps && (node.steps === 1 ? '1 step' : `${node.steps} steps`)].filter(Boolean).join(' · ')}</span>
              </span>
            </button>
          ))}
        </div>
      </div>
      <p className="text-xs text-faint">Drag or scroll to pan · Arrow keys select · Enter opens · Esc returns</p>
    </div>
  )
}
