import { createElement, type ReactElement, type ComponentProps } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, expect, it, vi } from 'vitest'
import { Tree } from './Tree'

const prepare = vi.fn()
type Button = ComponentProps<'button'>
let row: Button
vi.mock('@/features/pdf', () => ({ prepare: (...args: unknown[]) => prepare(...args) }))
vi.mock('@/models/places', () => ({ placeOf: () => ({}) }))
vi.mock('@/models/sessions', () => ({ useServerOf: () => 'local' }))
vi.mock('@/models/workbench/changes', () => ({ useGit: () => ({ data: { folder: '/docs' } }) }))
vi.mock('@/models/workbench/files', () => ({ isPdfPath: (path: string) => /\.pdf$/i.test(path) }))
vi.mock('@/models/notices', () => ({}))
vi.mock('@/models/overlay', () => ({}))
vi.mock('@/models/workbench/discard', () => ({}))
vi.mock('@tanstack/react-virtual', () => ({ useVirtualizer: () => ({ getTotalSize: () => 26, getVirtualItems: () => [{ index: 0, start: 0 }] }) }))
vi.mock('@/ui', () => ({
  ContextMenu: ({ children }: { children: ReactElement<Button> }) => { row = children.props; return null },
  ContextMenuItem: () => null, Chevron: () => null, Icon: () => null,
}))

function show(path: string, folder = false) {
  const onOpen = vi.fn()
  const onToggle = vi.fn()
  const node = { name: path, path, folder, ignored: false, children: [] }
  renderToStaticMarkup(createElement(Tree, { session: 's', rows: [{ node, depth: 0, open: false }], onOpen, onToggle }))
  return { onOpen, onToggle }
}
const press = (button = 0, shiftKey = false) => row.onPointerDown?.({ button, shiftKey, currentTarget: {} } as React.PointerEvent<HTMLButtonElement>)
const click = () => row.onClick?.({} as React.MouseEvent<HTMLButtonElement>)
afterEach(() => { vi.useRealTimers() })

it('prepares a PDF after 65 ms of uninterrupted hover', () => {
  vi.useFakeTimers()
  show('a.PDF')
  const enter = () => row.onPointerEnter?.({ currentTarget: { closest: () => ({ querySelector: () => ({ clientWidth: 800 }) }) } } as unknown as React.PointerEvent<HTMLButtonElement>)
  enter()
  vi.advanceTimersByTime(64)
  expect(prepare).not.toHaveBeenCalled()
  row.onPointerLeave?.({} as React.PointerEvent<HTMLButtonElement>)
  vi.advanceTimersByTime(65)
  expect(prepare).not.toHaveBeenCalled()
  enter()
  vi.advanceTimersByTime(65)
  expect(prepare).toHaveBeenCalledExactlyOnceWith('s', 'a.PDF', 800, '/docs/a.PDF')
})

it('opens a PDF on primary press and ignores the following click', () => {
  const { onOpen } = show('a.pdf')
  press()
  expect(onOpen).toHaveBeenCalledExactlyOnceWith('a.pdf', false)
  click()
  expect(onOpen).toHaveBeenCalledOnce()
})

it('keeps click behavior for secondary and modified presses, folders and Markdown', () => {
  for (const [path, button, shift] of [['a.pdf', 2, false], ['a.pdf', 0, true], ['a.md', 0, false]] as const) {
    const { onOpen } = show(path)
    press(button, shift)
    expect(onOpen).not.toHaveBeenCalled()
    click()
    expect(onOpen).toHaveBeenCalledExactlyOnceWith(path, false)
  }
  const { onToggle } = show('folder.pdf', true)
  press()
  expect(onToggle).not.toHaveBeenCalled()
  click()
  expect(onToggle).toHaveBeenCalledExactlyOnceWith('folder.pdf')
})
