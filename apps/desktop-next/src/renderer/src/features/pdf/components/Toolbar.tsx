import { useMemo, useState } from 'react'
import { useStore } from 'zustand'
import { Minus, PanelLeft, Plus, Search, Pencil, SlidersHorizontal, StickyNote } from 'lucide-react'
import { cn } from '@/lib/cn'
import { keyCaps, keysLabel } from '@/models/keys'
import { IconButton, Input, Menu, MenuCheckItem, MenuContent, MenuItem, MenuLabel, MenuSeparator, MenuTrigger } from '@/ui'
import type { Notebook } from '../notebook'
import type { Book } from '../book'
import { pageTyped, printed } from '../read/labels'
import type { PageTheme } from '../read/theme'
import type { Layout } from '../reading'
import { LiveText } from './LiveText'

const LAYOUTS: Record<Layout, string> = { continuous: 'Continuous scroll', book: 'Two pages', one_page: 'Single page' }
const PAPERS: Record<PageTheme, string> = { light: 'Light', sepia: 'Sepia', dark: 'Dark' }

export interface ToolbarProps {
  notebook: Notebook
  /** Too little room for all of it: the steps of the zoom are in the menu then. */
  narrow: boolean
  sidebar: boolean
  onSidebar(): void
}

export function Toolbar({ notebook, narrow, sidebar, onSidebar }: ToolbarProps) {
  const { book } = notebook
  const { scale, zoom, layout, theme, finding } = useStore(book.store)
  const tool = useStore(notebook.store, (state) => state.tool)
  const drawing = tool === 'pen' || tool === 'eraser'
  const step = (factor: number) => () => book.zoomBy(factor)
  return (
    <div role="toolbar" aria-label="PDF" className="flex h-9 shrink-0 items-center gap-0.5 border-b border-border px-1.5 text-xs text-muted-foreground">
      <IconButton icon={PanelLeft} label="Sidebar" shortcut={keyCaps('Mod+Alt+3')} active={sidebar} aria-pressed={sidebar} onClick={onSidebar} />
      <PageField book={book} />
      <span className="min-w-2 flex-1" />
      {!narrow && <IconButton icon={Minus} label="Zoom out" shortcut={keyCaps('Mod+-')} onClick={step(1 / 1.2)} />}
      <span className="w-10 text-center tabular-nums">{Math.round(scale * 100)}%</span>
      {!narrow && <IconButton icon={Plus} label="Zoom in" shortcut={keyCaps('Mod+=')} onClick={step(1.2)} />}
      <IconButton icon={StickyNote} label="Add note" shortcut={keyCaps('N')} active={tool === 'note'} aria-pressed={tool === 'note'} onClick={() => notebook.take('note')} />
      <IconButton icon={Pencil} label="Draw" shortcut={keyCaps('P')} active={drawing} aria-pressed={drawing} onClick={() => notebook.take(drawing ? undefined : 'pen')} />
      <IconButton icon={Search} label="Find in this PDF" shortcut={keyCaps('Mod+F')} active={finding} onClick={() => (finding ? book.closeFind() : book.openFind())} />
      <Menu>
        <MenuTrigger asChild>
          <IconButton icon={SlidersHorizontal} label="View" />
        </MenuTrigger>
        <MenuContent align="end" width={200}>
          <MenuLabel>Layout</MenuLabel>
          {(Object.keys(LAYOUTS) as Layout[]).map((one) => (
            <MenuCheckItem key={one} checked={one === layout} onSelect={() => book.layOutAs(one)}>
              {LAYOUTS[one]}
            </MenuCheckItem>
          ))}
          <MenuSeparator />
          <MenuLabel>Zoom</MenuLabel>
          <MenuCheckItem checked={zoom === 'fit_width'} onSelect={() => book.zoomTo('fit_width')}>
            Fit width
          </MenuCheckItem>
          <MenuCheckItem checked={zoom === 'fit_page'} onSelect={() => book.zoomTo('fit_page')}>
            Fit page
          </MenuCheckItem>
          <MenuCheckItem checked={typeof zoom === 'object' && Math.abs(scale - 1) < 0.005} hint={keysLabel('Mod+0')} onSelect={() => book.zoomTo({ scale: 1 / 0.75 })}>
            Actual size
          </MenuCheckItem>
          {narrow && (
            <>
              <MenuItem keys={keyCaps('Mod+=')} onSelect={step(1.2)}>
                Zoom in
              </MenuItem>
              <MenuItem keys={keyCaps('Mod+-')} onSelect={step(1 / 1.2)}>
                Zoom out
              </MenuItem>
            </>
          )}
          <MenuSeparator />
          <MenuLabel>Theme</MenuLabel>
          {(Object.keys(PAPERS) as PageTheme[]).map((one) => (
            <MenuCheckItem key={one} checked={one === theme} onSelect={() => book.paper(one)}>
              {PAPERS[one]}
            </MenuCheckItem>
          ))}
        </MenuContent>
      </Menu>
    </div>
  )
}

/** "Page 56 (70 of 541)": the number that is printed on it, and the file's own when that is another. */
function PageField({ book }: { book: Book }) {
  const { page, pages, labels } = useStore(book.store)
  const [typed, setTyped] = useState<string>()
  const [wrong, setWrong] = useState(false)
  const label = printed(labels, page)
  const go = () => {
    const to = typed === undefined ? undefined : pageTyped(labels, typed)
    if (typed?.trim() && !(to && to >= 1 && to <= pages)) return setWrong(true)
    if (to && to !== page) book.jump({ page: to, down: 0 })
    setTyped(undefined)
  }
  const shown = typed ?? label ?? String(page)
  const of = label && label !== String(page) ? `(${page} of ${pages})` : `of ${pages}`
  // As wide as the longest one, so the bar does not move, and is not drawn again, while pages fly by.
  const [most, longest] = useMemo(() => {
    const said = labels?.map((label, i) => label || String(i + 1)) ?? [String(pages)]
    return [Math.max(...said.map((one) => one.length)), said.some((one, i) => labels && one !== String(i + 1)) ? `(${pages} of ${pages})` : `of ${pages}`]
  }, [labels, pages])
  // Layers that are there and not drawn: LiveText shows what they say, and the field itself once the cursor is in it.
  const unseen = 'opacity-0 will-change-[opacity]'
  return (
    <span className="flex min-w-0 items-center gap-1.5 pl-1">
      Page
      <span className="group relative shrink-0" style={{ width: `${Math.min(Math.max(shown.length, most, 3), 9) + 2.5}ch` }}>
        <span aria-hidden className="absolute inset-0 rounded-control bg-field ring-1 ring-ring-control ring-inset group-hover:ring-ring-control-hover" />
        <Input
          aria-label="Page"
          aria-invalid={wrong}
          title={wrong ? "There's no page with this number" : undefined}
          value={shown}
          onFocus={(e) => e.target.select()}
          onChange={(e) => (setTyped(e.target.value), setWrong(false))}
          onBlur={() => (setTyped(undefined), setWrong(false))}
          onKeyDown={(e) => {
            if (e.key === 'Enter') go()
            else if (e.key === 'Escape' && typed !== undefined) {
              e.stopPropagation()
              setTyped(undefined)
              setWrong(false)
            }
          }}
          className={cn('peer relative block h-6 px-1 text-center text-xs focus:opacity-100 aria-invalid:ring-destructive', unseen)}
        />
        <LiveText text={shown} className="text-center text-foreground peer-focus:hidden" />
      </span>
      <span className="relative min-w-0 whitespace-nowrap tabular-nums">
        <span className={cn('absolute inset-0', unseen)}>{of}</span>
        <span aria-hidden className="invisible">{longest}</span>
        <LiveText text={of} />
      </span>
    </span>
  )
}
