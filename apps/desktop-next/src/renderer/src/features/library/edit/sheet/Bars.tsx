import { Bold, ChevronDown, Italic, PaintBucket, Plus, Redo2, Undo2 } from 'lucide-react'
import { type ReactNode, useState, useSyncExternalStore } from 'react'
import { cn } from '@/lib/cn'
import { keyCaps } from '@/models/keys'
import { Button, Dialog, Icon, IconButton, Menu, MenuCheckItem, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Popover, PopoverContent, PopoverTrigger, Textarea, Tooltip } from '@/ui'
import { columnName, type NumberFormat, SHEET_FILLS, SHEET_LIMITS } from '@shared/nexus-kit/sheet'
import type { Axis } from './edits'
import type { Grid } from './grid'
import { type Area, cellAt } from './places'

// What is around the grid: over it how cells look and what goes in, and under it the tabs.

const FORMATS: { value?: NumberFormat; label: string; hint: string }[] = [
  { label: 'Automatic', hint: '1234.5' },
  { value: 'number', label: 'Number', hint: '1,234.50' },
  { value: 'currency', label: 'Currency', hint: '$1,234.50' },
  { value: 'percent', label: 'Percent', hint: '12%' },
  { value: 'date', label: 'Date', hint: '2026-11-10' },
  { value: 'text', label: 'Plain text', hint: '1234.5' },
]
const useGrid = (grid: Grid) => useSyncExternalStore(grid.subscribe, () => grid.state)
const Line = () => <span className="mx-1 h-4 w-px shrink-0 bg-border" />

/** `row 3`, or `rows 3 to 5`. */
function linesOf(axis: Axis, { top, left, bottom, right }: Area): string {
  const [from, to] = axis === 'row' ? [`${top}`, `${bottom}`] : [columnName(left), columnName(right)]
  return from === to ? `${axis} ${from}` : `${axis}s ${from} to ${to}`
}

/** A menu that opens from a word. After it the keys are the grid's again. */
const Opens = ({ label, name, children }: { label: string; name?: string; children: ReactNode }) => (
  <Menu>
    <MenuTrigger asChild>
      <Button size="sm" variant="ghost" aria-label={name}>
        {label}
        <Icon icon={ChevronDown} size={14} />
      </Button>
    </MenuTrigger>
    <MenuContent>{children}</MenuContent>
  </Menu>
)

export function Tools({ grid }: { grid: Grid }) {
  useGrid(grid)
  const [filling, setFilling] = useState(false)
  /** The options of a list, while they are written. */
  const [options, setOptions] = useState<string>()
  const { tab, area } = grid
  const format = cellAt(tab, grid.state.at)?.format ?? {}
  const number = format.number === 'general' ? undefined : format.number
  /** Does it once the menu is gone, and gives the keys back to the grid. */
  const then = (does: () => unknown) => ({ movesFocus: true, onSelect: () => (grid.focus(), does()) })
  const [high, wide] = [area.bottom - area.top + 1, area.right - area.left + 1]
  const some = (count: number, one: string, where: string) => (count === 1 ? `${one[0]!.toUpperCase()}${one.slice(1)} ${where}` : `${count} ${one}s ${where}`)
  const fill = (background: string | undefined) => {
    setFilling(false)
    grid.style({ background })
    grid.focus()
  }
  const freeze = (axis: Axis, now: number, next: number, most: number) => (
    <>
      {now > 0 && <MenuItem {...then(() => grid.freeze(axis, 0))}>{`Unfreeze ${axis}s`}</MenuItem>}
      {now !== next && next <= most && <MenuItem {...then(() => grid.freeze(axis, next))}>{`Freeze ${linesOf(axis, { top: 1, left: 1, bottom: next, right: next })}`}</MenuItem>}
    </>
  )
  const list = (next: readonly string[]) => {
    grid.list(next)
    setOptions(undefined)
  }
  return (
    // A press on it leaves the focus, and so the keys, with the grid.
    <div role="toolbar" aria-label="Sheet" onMouseDown={(event) => event.preventDefault()} className="flex h-10 shrink-0 items-center gap-0.5 overflow-x-auto border-b border-border px-2 [&>*]:shrink-0">
      <IconButton icon={Undo2} label="Undo" shortcut={keyCaps('Mod+Z')} disabled={!grid.canUndo} onClick={grid.undo} />
      <IconButton icon={Redo2} label="Redo" shortcut={keyCaps('Mod+Shift+Z')} disabled={!grid.canRedo} onClick={grid.redo} />
      <Line />
      <IconButton icon={Bold} label="Bold" shortcut={keyCaps('Mod+B')} active={!!format.bold} aria-pressed={!!format.bold} onClick={() => grid.toggle('bold')} />
      <IconButton icon={Italic} label="Italic" shortcut={keyCaps('Mod+I')} active={!!format.italic} aria-pressed={!!format.italic} onClick={() => grid.toggle('italic')} />
      <Popover open={filling} onOpenChange={setFilling}>
        <Tooltip label="Fill color">
          <PopoverTrigger asChild>
            <button type="button" aria-label="Fill color" className="transition-state press flex size-7 flex-col items-center justify-center gap-px rounded-sm text-icon hover:bg-hover hover:text-foreground data-[state=open]:bg-selected">
              <Icon icon={PaintBucket} size={14} />
              <span className="h-1 w-4 rounded-full ring-1 ring-ring-control ring-inset" style={{ backgroundColor: format.background }} />
            </button>
          </PopoverTrigger>
        </Tooltip>
        <PopoverContent align="start" className="w-auto p-2">
          <div role="radiogroup" aria-label="Fill color" className="flex gap-1">
            {[{ label: 'No fill', color: undefined }, ...SHEET_FILLS].map(({ label, color }) => (
              <button key={label} type="button" role="radio" aria-checked={color === format.background} aria-label={label} title={label} onClick={() => fill(color)} className={cn('transition-state flex size-6 items-center justify-center rounded-full hover:bg-hover', color === format.background && 'ring-2 ring-foreground')}>
                <span className="relative size-4 overflow-hidden rounded-full ring-1 ring-ring-control-hover ring-inset" style={{ backgroundColor: color }}>
                  {!color && <span className="absolute top-1/2 -left-px h-px w-5 -rotate-45 bg-destructive" />}
                </span>
              </button>
            ))}
          </div>
        </PopoverContent>
      </Popover>
      <Opens label={FORMATS.find(({ value }) => value === number)!.label} name="Number format">
        {FORMATS.map(({ value, label, hint }) => (
          <MenuCheckItem key={label} checked={value === number} hint={hint} {...then(() => grid.style({ number: value, decimals: undefined, currency: undefined }))}>
            {label}
          </MenuCheckItem>
        ))}
      </Opens>
      <Line />
      <Opens label="Insert">
        <MenuItem {...then(() => grid.insert('row'))}>{some(high, 'row', 'above')}</MenuItem>
        <MenuItem {...then(() => grid.insert('row', true))}>{some(high, 'row', 'below')}</MenuItem>
        <MenuItem {...then(() => grid.insert('column'))}>{some(wide, 'column', 'left')}</MenuItem>
        <MenuItem {...then(() => grid.insert('column', true))}>{some(wide, 'column', 'right')}</MenuItem>
        <MenuSeparator />
        <MenuItem movesFocus onSelect={() => setOptions((grid.options ?? []).join('\n'))}>
          Dropdown…
        </MenuItem>
      </Opens>
      <Opens label="Edit">
        <MenuItem keys={keyCaps('Mod+D')} {...then(grid.fill)}>
          Fill down
        </MenuItem>
        <MenuSeparator />
        {freeze('row', tab.frozen?.rows ?? 0, area.bottom, SHEET_LIMITS.frozenRows)}
        {freeze('column', tab.frozen?.columns ?? 0, area.right, SHEET_LIMITS.frozenColumns)}
        <MenuSeparator />
        <MenuItem destructive {...then(() => grid.delete('row'))}>{`Delete ${linesOf('row', area)}`}</MenuItem>
        <MenuItem destructive {...then(() => grid.delete('column'))}>{`Delete ${linesOf('column', area)}`}</MenuItem>
      </Opens>
      {options !== undefined && (
        <Dialog
          open
          onOpenChange={() => (setOptions(undefined), grid.focus())}
          title={`Dropdown for ${grid.name}`}
          cancel="Cancel"
          footer={
            <>
              {grid.options && <Button onClick={() => (list([]), grid.focus())}>Remove</Button>}
              <Button variant="primary" disabled={!options.trim()} onClick={() => (list(options.split('\n')), grid.focus())}>
                Save
              </Button>
            </>
          }
        >
          <Textarea autoFocus aria-label="Options, one on each line" placeholder="One option on each line" rows={6} value={options} onChange={(event) => setOptions(event.target.value)} />
        </Dialog>
      )}
    </div>
  )
}

/** The name of a tab, while it is written. */
function Name({ grid, id, name, onDone }: { grid: Grid; id: string; name: string; onDone(): void }) {
  const [text, setText] = useState(name)
  return (
    <input
      autoFocus
      aria-label="Tab name"
      value={text}
      size={Math.max(4, text.length)}
      onFocus={(event) => event.target.select()}
      onChange={(event) => setText(event.target.value)}
      onKeyDown={(event) => {
        event.stopPropagation()
        if (event.nativeEvent.isComposing || (event.key !== 'Enter' && event.key !== 'Escape')) return
        event.preventDefault()
        // A name that the tab cannot have stays to be changed. Over the sheet it says why.
        if (event.key === 'Enter' && !grid.rename(id, text)) return
        onDone()
        grid.focus()
      }}
      onBlur={() => (grid.rename(id, text), onDone())}
      className="selectable mx-1 h-6 rounded-xs bg-field px-1.5 text-sm text-foreground ring-1 ring-ring-field outline-none ring-inset"
    />
  )
}

export function SheetTabs({ grid }: { grid: Grid }) {
  const { sheet } = useGrid(grid)
  const [naming, setNaming] = useState<string>()
  const here = grid.tab.id
  return (
    <div className="flex h-9 shrink-0 items-center border-t border-border">
      <div role="tablist" aria-label="Tabs of the sheet" className="scroll-x flex h-full min-w-0 items-stretch">
        {sheet.tabs.map(({ id, name }) =>
          naming === id ? (
            <span key={id} className="flex shrink-0 items-center border-r border-border">
              <Name grid={grid} id={id} name={name} onDone={() => setNaming(undefined)} />
            </span>
          ) : (
            <span key={id} className={cn('flex shrink-0 items-center border-r border-border text-sm', id === here ? 'bg-selected text-foreground' : 'text-muted-foreground hover:bg-hover')}>
              <button type="button" role="tab" aria-selected={id === here} onClick={() => (grid.show(id), grid.focus())} onDoubleClick={() => grid.readonly || setNaming(id)} className={cn('h-full max-w-56 truncate pl-3', id === here && !grid.readonly ? 'pr-1' : 'pr-3')}>
                {name}
              </button>
              {id === here && !grid.readonly && (
                <Menu>
                  <MenuTrigger asChild>
                    <IconButton size="sm" icon={ChevronDown} label={`Options of ${name}`} tooltip={false} className="mr-1" />
                  </MenuTrigger>
                  <MenuContent side="top">
                    <MenuItem movesFocus onSelect={() => setNaming(id)}>
                      Rename
                    </MenuItem>
                    <MenuItem destructive disabled={sheet.tabs.length < 2} movesFocus onSelect={() => (grid.remove(id), grid.focus())}>
                      Delete
                    </MenuItem>
                  </MenuContent>
                </Menu>
              )}
            </span>
          ),
        )}
      </div>
      {!grid.readonly && <IconButton icon={Plus} label="Add a tab" side="top" className="mx-1" onClick={() => (grid.add(), grid.focus())} />}
    </div>
  )
}
