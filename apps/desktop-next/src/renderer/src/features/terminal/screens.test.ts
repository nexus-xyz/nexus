import { expect, test, vi } from 'vitest'
import { textOnShells } from '@/models/workbench/shellText'
import { fontReady, screenOf } from './screens'

const ended = vi.hoisted(() => [] as string[])
const began = vi.hoisted(() => [] as string[])
vi.mock('@xterm/xterm', () => ({
  Terminal: class {
    options = {}
    buffer = { active: { length: 2, getLine: (at: number) => ({ isWrapped: at === 1, translateToString: () => ['Local: http://local', 'host:5173'][at] }) } }
    loadAddon() {}
    onData() {}
    onResize() {}
    attachCustomKeyEventHandler() {}
    open() {}
    dispose() {}
  },
}))
vi.mock('@xterm/addon-fit', () => ({
  FitAddon: class {
    fit() {}
  },
}))
vi.mock('@xterm/addon-search', () => ({ SearchAddon: class {} }))
vi.mock('@xterm/addon-web-links', () => ({ WebLinksAddon: class {} }))
vi.mock('@/models/workbench/server', () => ({ serverOf: () => 'local' }))
vi.mock('@/models/workbench/terminals', () => ({ sizeShellsWith: () => {} }))
vi.mock('@/services/core', () => ({ newKey: () => 'k', core: () => ({ watchTerminal: (_: string, terminal: string) => (began.push(terminal), { end: () => ended.push(terminal) }) }) }))
vi.mock('@/services/platform', () => ({}))

const page = () => {
  vi.stubGlobal('document', {
    documentElement: {},
    fonts: { load: async () => [] },
    body: { appendChild: () => ({ style: {}, remove() {} }) },
    createElement: () => ({ isConnected: false, remove() {} }),
  })
  vi.stubGlobal('getComputedStyle', () => ({ getPropertyValue: () => '', color: '' }))
}
/** Shows a terminal in a pane that keeps its size from now on. */
async function show(id: string) {
  const screen = screenOf('s', id, false)
  Object.assign(screen.element, { isConnected: true, clientWidth: 400 })
  await fontReady()
  screen.fit()
  return screen
}

test('a terminal is read only when its pane has stopped moving, so old lines are drawn at their own width', async () => {
  page()
  vi.useFakeTimers()
  const screen = await show('moving')
  for (let frame = 0; frame < 10; frame++) {
    vi.advanceTimersByTime(16)
    screen.fit()
  }
  expect(began).toEqual([])
  vi.advanceTimersByTime(60)
  screen.fit()
  vi.advanceTimersByTime(60)
  expect(began).toEqual(['moving'])
  const gone = await show('gone')
  gone.dispose()
  vi.advanceTimersByTime(60)
  expect(began).toEqual(['moving'])
  screen.dispose()
  vi.useRealTimers()
  ended.length = 0
})

test('terminals that no view shows are let go, oldest first; a shown one stays', async () => {
  page()
  vi.useFakeTimers()
  await show('shown')
  // Each was shown, and then hidden.
  for (const id of ['1', '2', '3', '4', '5']) {
    const { element } = await show(id)
    vi.advanceTimersByTime(60)
    Object.assign(element, { isConnected: false })
  }
  // Looked at again, so it is not the oldest.
  screenOf('s', '1', false)
  screenOf('s', '6', false)
  screenOf('s', '7', false)
  expect(ended).toEqual(['2', '3'])
  // The Browser reads them without the terminal's code.
  expect(textOnShells('s')).toContain('Local: http://localhost:5173')
  expect(textOnShells('another')).toBe('')
})
