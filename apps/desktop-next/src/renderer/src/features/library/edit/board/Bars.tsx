import { AlignCenterHorizontal, AlignCenterVertical, AlignEndHorizontal, AlignEndVertical, AlignStartHorizontal, AlignStartVertical, BringToFront, Circle, Copy, Diamond, Ellipsis, Frame, Hand, Maximize, Minus, MousePointer2, MoveUpRight, Pencil, Plus, Redo2, SendToBack, Square, StickyNote, Trash2, Type, Undo2 } from 'lucide-react'
import { type ReactNode, useSyncExternalStore } from 'react'
import { cn } from '@/lib/cn'
import { keyCaps } from '@/models/keys'
import { Button, type IconType, IconButton, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Popover, PopoverContent, PopoverTrigger, Segmented, Tooltip } from '@/ui'
import { ASKS } from './ask'
import { type Color, COLORS, type Kind, type Shape } from './board'
import { HUES } from './Drawn'
import type { Side } from './moves'
import { KEYS, type Tool, type Whiteboard } from './whiteboard'

// What floats over a whiteboard: the tools, how far it is zoomed, and how the selected shapes look.

const TOOLS: [Tool, IconType, string][] = [
  ['select', MousePointer2, 'Select'],
  ['hand', Hand, 'Move the board'],
  ['sticky', StickyNote, 'Sticky note'],
  ['rect', Square, 'Rectangle'],
  ['ellipse', Circle, 'Ellipse'],
  ['diamond', Diamond, 'Diamond'],
  ['text', Type, 'Text'],
  ['connector', MoveUpRight, 'Arrow'],
  ['stroke', Pencil, 'Pen'],
  ['frame', Frame, 'Frame'],
]
const keyOf = (tool: Tool) => Object.keys(KEYS).find((key) => KEYS[key] === tool)!.toUpperCase()
const COLOR_NAMES: Record<Color, string> = { ink: 'Black', gray: 'Gray', ice: 'Blue', apricot: 'Orange', mint: 'Green', iris: 'Violet', orchid: 'Pink', red: 'Red' }
const FILLS = [{ value: 'none', label: 'None' }, { value: 'tint', label: 'Light' }, { value: 'solid', label: 'Solid' }] as const
const SIZES = [{ value: 's', label: 'S' }, { value: 'm', label: 'M' }, { value: 'l', label: 'L' }, { value: 'xl', label: 'XL' }] as const
const ARROWS = [{ value: 'none', label: 'None' }, { value: 'end', label: 'End' }, { value: 'start', label: 'Start' }, { value: 'both', label: 'Both' }] as const
const ROUTES = [{ value: 'straight', label: 'Straight' }, { value: 'elbow', label: 'Corners' }] as const
const SIDES: [Side, IconType, string][] = [
  ['left', AlignStartVertical, 'Left'],
  ['center', AlignCenterVertical, 'Center'],
  ['right', AlignEndVertical, 'Right'],
  ['top', AlignStartHorizontal, 'Top'],
  ['middle', AlignCenterHorizontal, 'Middle'],
  ['bottom', AlignEndHorizontal, 'Bottom'],
]
const CLOSED: Kind[] = ['rect', 'ellipse', 'diamond']

const Bar = ({ label, className, children }: { label: string; className: string; children: ReactNode }) => (
  // A press on it leaves the focus, and so the keys, with the board.
  <div role="toolbar" aria-label={label} onMouseDown={(event) => event.preventDefault()} className={cn('absolute z-10 flex items-center gap-0.5 rounded-control bg-lid p-1 shadow-pop ring-1 ring-ring-menu', className)}>
    {children}
  </div>
)
const Line = () => <span className="mx-1 h-4 w-px shrink-0 bg-border" />
const useBoard = (board: Whiteboard) => useSyncExternalStore(board.subscribe, () => board.state)

export function Tools({ board }: { board: Whiteboard }) {
  const { tool } = useBoard(board)
  return (
    <Bar label="Tools" className="bottom-3 left-1/2 max-w-[calc(100%-1rem)] -translate-x-1/2 overflow-x-auto">
      {TOOLS.map(([one, icon, label]) => (
        <IconButton key={one} icon={icon} label={label} shortcut={keyCaps(keyOf(one))} side="top" active={tool === one} aria-pressed={tool === one} onClick={() => board.pick(one)} />
      ))}
      <Line />
      <IconButton icon={Undo2} label="Undo" shortcut={keyCaps('Mod+Z')} side="top" onClick={board.undo} />
      <IconButton icon={Redo2} label="Redo" shortcut={keyCaps('Mod+Shift+Z')} side="top" onClick={board.redo} />
    </Bar>
  )
}

export function Zoom({ board }: { board: Whiteboard }) {
  const { camera } = useBoard(board)
  return (
    <Bar label="Zoom" className="right-3 bottom-3 @max-4xl:hidden">
      <IconButton icon={Minus} label="Zoom out" shortcut={keyCaps('-')} side="top" onClick={board.zoomOut} />
      <Tooltip label="Actual size" shortcut={keyCaps('Shift+0')} side="top">
        <Button size="sm" variant="ghost" className="w-12 px-0 tabular-nums" onClick={board.actual}>
          {Math.round(camera.zoom * 100)}%
        </Button>
      </Tooltip>
      <IconButton icon={Plus} label="Zoom in" shortcut={keyCaps('=')} side="top" onClick={board.zoomIn} />
      <IconButton icon={Maximize} label="Show all" shortcut={keyCaps('Shift+1')} side="top" onClick={board.fit} />
    </Bar>
  )
}

/** What all of them have. Undefined: they differ. */
function shared<T>(shapes: readonly Shape[], of: (shape: Shape) => T): T | undefined {
  const [first, ...rest] = shapes.map(of)
  return rest.every((one) => one === first) ? first : undefined
}
const Row = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="flex items-center justify-between gap-4">
    <span className="text-muted-foreground">{label}</span>
    {children}
  </div>
)
/** One colour, or the first two of several. */
const Dot = ({ colors: [one, two = one] }: { colors: readonly Color[] }) => <span className="size-4 rounded-full ring-1 ring-ring-control ring-inset" style={{ backgroundImage: `linear-gradient(90deg, ${HUES[one!]} 50%, ${HUES[two!]} 50%)` }} />

/** `onAsk`: the person may ask Nexus about the shapes. */
export function Look({ board, onAsk }: { board: Whiteboard; onAsk?(words: string): void }) {
  const { shapes, selected, doing, writing } = useBoard(board)
  const some = selected.flatMap((id) => shapes[id] ?? [])
  if (!some.length || writing || (doing && doing.is !== 'pick')) return null
  const closed = some.filter(({ type }) => CLOSED.includes(type))
  const lines = some.filter(({ type }) => type === 'connector')
  const colors = [...new Set(some.map((shape) => shape.color))]
  const color = colors.length === 1 ? colors[0] : undefined
  return (
    <Bar label="Selection" className="top-3 left-1/2 w-max -translate-x-1/2 animate-arrive gap-1">
      <Popover>
        <Tooltip label="Color">
          <PopoverTrigger asChild>
            <button type="button" aria-label="Color" className="transition-state press flex size-7 items-center justify-center rounded-sm hover:bg-hover data-[state=open]:bg-selected">
              <Dot colors={colors} />
            </button>
          </PopoverTrigger>
        </Tooltip>
        <PopoverContent align="start" className="w-60 space-y-3">
          <div role="radiogroup" aria-label="Color" className="flex justify-between">
            {COLORS.map((one) => (
              <button key={one} type="button" role="radio" aria-checked={one === color} aria-label={COLOR_NAMES[one]} title={COLOR_NAMES[one]} onClick={() => board.style({ color: one })} className={cn('transition-state flex size-6 items-center justify-center rounded-full hover:bg-hover', one === color && 'ring-2 ring-foreground')}>
                <Dot colors={[one]} />
              </button>
            ))}
          </div>
          {closed.length > 0 && (
            <Row label="Fill">
              <Segmented size="sm" label="Fill" value={shared(closed, ({ fill = 'tint' }) => fill) ?? ('' as 'tint')} options={FILLS} onValueChange={(fill) => board.style({ fill }, CLOSED)} />
            </Row>
          )}
        </PopoverContent>
      </Popover>
      {some.some(({ type }) => type !== 'frame') && <Segmented size="sm" label="Size" value={shared(some, ({ size = 'm' }) => size) ?? ('' as 'm')} options={SIZES} onValueChange={(size) => board.style({ size })} />}
      {lines.length > 0 && (
        <Popover>
          <PopoverTrigger asChild>
            <IconButton icon={MoveUpRight} label="Arrow" />
          </PopoverTrigger>
          <PopoverContent align="center" className="w-72 space-y-3">
            <Row label="Tips">
              <Segmented size="sm" label="Tips" value={shared(lines, ({ arrows = 'end' }) => arrows) ?? ('' as 'end')} options={ARROWS} onValueChange={(arrows) => board.style({ arrows }, ['connector'])} />
            </Row>
            <Row label="Path">
              <Segmented size="sm" label="Path" value={shared(lines, ({ route = 'straight' }) => route) ?? ('' as 'straight')} options={ROUTES} onValueChange={(route) => board.style({ route }, ['connector'])} />
            </Row>
          </PopoverContent>
        </Popover>
      )}
      {some.length > 1 && (
        <Menu>
          <MenuTrigger asChild>
            <IconButton icon={AlignStartVertical} label="Align" />
          </MenuTrigger>
          <MenuContent>
            {SIDES.map(([side, icon, label]) => (
              <MenuItem key={side} icon={icon} onSelect={() => board.align(side)}>
                {label}
              </MenuItem>
            ))}
          </MenuContent>
        </Menu>
      )}
      <Menu>
        <MenuTrigger asChild>
          <IconButton icon={Ellipsis} label="More" />
        </MenuTrigger>
        <MenuContent width={200}>
          <MenuItem icon={BringToFront} keys={keyCaps(']')} onSelect={() => board.layer('front')}>
            Bring to front
          </MenuItem>
          <MenuItem icon={SendToBack} keys={keyCaps('[')} onSelect={() => board.layer('back')}>
            Send to back
          </MenuItem>
          <MenuItem icon={Copy} keys={keyCaps('Mod+D')} onSelect={board.duplicate}>
            Duplicate
          </MenuItem>
          <MenuSeparator />
          <MenuItem icon={Trash2} destructive keys={keyCaps('Backspace')} onSelect={board.remove}>
            Delete
          </MenuItem>
        </MenuContent>
      </Menu>
      {onAsk && (
        <>
          <Line />
          <Menu>
            <MenuTrigger asChild>
              <Button size="sm" variant="ghost">
                Ask Nexus
              </Button>
            </MenuTrigger>
            <MenuContent>
              {ASKS.map(({ label, words }) => (
                <MenuItem key={label} onSelect={() => onAsk(words)}>
                  {label}
                </MenuItem>
              ))}
            </MenuContent>
          </Menu>
        </>
      )}
    </Bar>
  )
}
