import { FitAddon } from '@xterm/addon-fit'
import { SearchAddon } from '@xterm/addon-search'
import { WebLinksAddon } from '@xterm/addon-web-links'
import { Terminal } from '@xterm/xterm'
import '@xterm/xterm/css/xterm.css'
import { onScopeReset } from '@/models/scope'
import { decode, encodeText } from '@/models/workbench/bytes'
import { codeOf, limit, serverOf } from '@/models/workbench/server'
import { readShellsWith } from '@/models/workbench/shellText'
import { readTerminals, sizeShellsWith } from '@/models/workbench/terminals'
import { typing } from '@/models/workbench/typing'
import { core, newKey } from '@/services/core'
import { call, platform } from '@/services/platform'
import { notify } from '@/models/notices'
import { openTool } from '@/models/pane'
import { inSession } from '@/models/change'

// One xterm per terminal, kept while the window lives, so a tool switch keeps the scrollback and the selection. After a
// reload the server sends again what it keeps.

export interface Screen {
  term: Terminal
  search: SearchAddon
  /** The element xterm draws in. A view puts it in its own place. */
  element: HTMLDivElement
  fit(): void
  /** Undefined while it runs. Null: a signal ended it. */
  ended(): number | null | undefined
  onEnded(listener: () => void): () => void
  dispose(): void
}

/** How many screens that no view shows are kept. Each holds its scrollback and a watch; the server sends it again. */
const UNSEEN = 4
/** A pane that kept its size this long has stopped moving. */
const SETTLED_MS = 60

/** In the order they were last asked for. */
const screens = new Map<string, Screen>()
/** Lets the oldest of those that nobody looks at go. */
function spare() {
  const unseen = [...screens.values()].filter((screen) => !screen.element.isConnected)
  for (const screen of unseen.slice(0, Math.max(0, unseen.length - UNSEEN))) screen.dispose()
}
onScopeReset(() => {
  for (const screen of screens.values()) screen.dispose()
})

/** The colour that a CSS variable has right now, as xterm needs it. */
function colour(variable: string): string {
  const probe = document.body.appendChild(document.createElement('span'))
  probe.style.color = `var(${variable})`
  const value = getComputedStyle(probe).color
  probe.remove()
  return value
}
const theme = () => ({
  background: colour('--color-well'),
  foreground: colour('--color-foreground'),
  cursor: colour('--color-foreground'),
  cursorAccent: colour('--color-well'),
  selectionBackground: colour('--color-code-selection'),
  // Readable on the well in both themes.
  black: colour('--color-muted-foreground'),
  brightBlack: colour('--color-faint'),
  red: colour('--color-destructive'),
  green: colour('--color-success'),
  yellow: colour('--color-waiting'),
  blue: colour('--color-info'),
  cyan: colour('--color-working'),
  white: colour('--color-secondary'),
})
const repaint = () => requestAnimationFrame(() => screens.forEach(({ term }) => (term.options.theme = theme())))
if (typeof window !== 'undefined') {
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', repaint)
  new MutationObserver(repaint).observe(document.documentElement, { attributeFilter: ['data-theme'] })
}

/** An address of this computer opens in the Browser beside the shell, with the person's own browser one press away. */
function openLink(session: string, url: string) {
  const outside = () => void call('app.openExternal', { url })
  if (!platform().has.desktop || !/^https?:\/\/(localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\])(?![\w.-])/i.test(url)) return outside()
  openTool(session, 'browser')
  void call('app.web.open', { session, address: url, newTab: true }).then((opened) => {
    if (!opened) return outside()
    notify('Opened in the Browser here', { action: { label: 'Use my browser', run: outside } })
  }, outside)
}

const fontFamily = () => getComputedStyle(document.documentElement).getPropertyValue('--font-mono') || 'monospace'
let fontHere = false
let fontComes: Promise<void> | undefined
/** xterm measures its cell when it opens. `document.fonts.ready` does not wait for a font that nothing used yet. */
export const fontReady = () =>
  (fontComes ??= document.fonts
    .load(`12px ${fontFamily()}`)
    .catch(() => {})
    .then(() => void (fontHere = true)))

let last = { cols: 80, rows: 24 }
/** What a screen leaves of the pane's width: the space on its left, and xterm's scroll bar. */
const BESIDE = 12 + 14
/** The size a new shell gets: as wide as the panel now, or as the last one while the panel is closed. */
sizeShellsWith(async () => {
  await fontReady()
  const pane = document.querySelector('[data-terminals]')?.clientWidth
  const probe = document.body.appendChild(document.createElement('span'))
  probe.style.cssText = `position:absolute;visibility:hidden;font:12px ${fontFamily()}`
  probe.textContent = 'W'.repeat(32)
  const cell = probe.getBoundingClientRect().width / 32
  probe.remove()
  return { ...last, cols: pane && cell ? Math.max(2, Math.floor((pane - BESIDE) / cell)) : last.cols }
})

/** The app's own keys that go past a shell: those of the panel, the one that splits it, and the one that gives the message box what is selected. */
export const passes = (e: KeyboardEvent) =>
  (e.ctrlKey && e.code === 'Backquote') ||
  (e.ctrlKey && e.shiftKey && !e.altKey && e.code === 'Digit5') ||
  (e.code === 'KeyL' && (platform().os === 'mac' ? e.metaKey && !e.shiftKey && !e.ctrlKey : e.ctrlKey && e.shiftKey))

export function screenOf(session: string, terminal: string, readOnly: boolean): Screen {
  const id = `${session}/${terminal}`
  const had = screens.get(id)
  if (had) {
    had.term.options.disableStdin = readOnly
    screens.delete(id)
    screens.set(id, had)
    return had
  }
  spare()

  const term = new Terminal({
    fontFamily: fontFamily(),
    fontSize: 12,
    lineHeight: 1.2,
    scrollback: 10_000,
    cursorBlink: false,
    disableStdin: readOnly,
    screenReaderMode: false,
    theme: theme(),
  })
  const search = new SearchAddon()
  const fitter = new FitAddon()
  term.loadAddon(search)
  term.loadAddon(fitter)
  term.loadAddon(new WebLinksAddon((_, url) => openLink(session, url)))

  const element = document.createElement('div')
  element.className = 'h-full w-full'
  let drawn = false
  let ended: number | null | undefined
  const listeners = new Set<() => void>()

  // The client goes on after the last byte through every reconnect.
  const read = () => core(serverOf(session)).watchTerminal(session, terminal, 0, (item) => {
    if (item.kind === 'restarted') return term.reset()
    if (item.kind === 'ended') return term.writeln(`\r\n\x1b[31m${item.error.message}\x1b[0m`)
    if (item.kind !== 'push') return
    const { event, payload } = item.push
    if (event === 'terminalOutput') {
      if (payload.truncated) {
        term.reset()
        // Hiding a shell from the agent drops its first prompt, which is no news.
        if (drawn || payload.at > 4096) term.writeln('\x1b[2m[Earlier output is no longer buffered.]\x1b[0m')
      }
      drawn = true
      term.write(decode(payload.data))
    } else if (event === 'terminalExit') {
      ended = payload.exitCode ?? null
      term.options.disableStdin = true
      listeners.forEach((l) => l())
      void readTerminals(session)
    }
  })

  const type = typing({
    write: (data, idempotencyKey) => inSession(session, 'writeTerminal', { terminal, data: encodeText(data), idempotencyKey }),
    // A character is at most three bytes of the limit.
    most: () => Math.floor(limit(session, 'terminalWriteBytes', 65_536) / 3),
    busy: (error) => codeOf(error) === 'terminal_input_busy',
    newKey,
    dropped: () => term.writeln('\r\n\x1b[31mNot everything you typed was sent. Type it again.\x1b[0m'),
  })
  term.onData((data) => {
    if (ended === undefined) void type(data)
  })

  let resize: ReturnType<typeof setTimeout> | undefined
  term.onResize(({ cols, rows }) => {
    clearTimeout(resize)
    resize = setTimeout(() => {
      if (ended === undefined && !readOnly) inSession(session, 'resizeTerminal', { terminal, cols, rows }).catch(() => {})
    }, 100)
  })

  term.attachCustomKeyEventHandler((e) => {
    // The app's own shortcuts for the terminal go past it.
    if (passes(e)) return false
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.code === 'KeyF') return false
    if (e.type === 'keydown' && e.code === 'KeyC' && ((e.ctrlKey && e.shiftKey) || e.metaKey) && term.hasSelection()) {
      e.preventDefault()
      void navigator.clipboard.writeText(term.getSelection())
      return false
    }
    return true
  })

  let opened = false
  let watch: ReturnType<typeof read> | undefined
  let settles: ReturnType<typeof setTimeout> | undefined
  // fit, ended and onEnded are passed around on their own.
  const screen: Screen = {
    term,
    search,
    element,
    fit: () => {
      if (!element.isConnected || element.clientWidth === 0) return
      if (!fontHere) return void fontReady().then(screen.fit)
      if (!opened) {
        term.open(element)
        opened = true
      }
      fitter.fit()
      last = { cols: term.cols, rows: term.rows }
      // What the server kept was drawn for the shell's width. It is read once the pane, which slides in, has its own.
      if (watch) return
      clearTimeout(settles)
      settles = setTimeout(() => (watch = read()), SETTLED_MS)
    },
    ended: () => ended,
    onEnded(listener) {
      listeners.add(listener)
      return () => void listeners.delete(listener)
    },
    dispose() {
      clearTimeout(settles)
      watch?.end()
      term.dispose()
      element.remove()
      screens.delete(id)
    },
  }
  screens.set(id, screen)
  return screen
}

/** The last lines of the session's shells that this window has drawn, wrapped lines joined. */
function textOnScreens(session: string, lines = 300) {
  let text = ''
  for (const [id, { term }] of screens) {
    if (!id.startsWith(`${session}/`)) continue
    const buffer = term.buffer.active
    for (let at = Math.max(0, buffer.length - lines); at < buffer.length; at++) {
      const line = buffer.getLine(at)
      if (line) text += (line.isWrapped ? '' : '\n') + line.translateToString(true)
    }
    text += '\n'
  }
  return text
}
readShellsWith((session) => textOnScreens(session))

export const forget = (session: string, terminal: string) => screens.get(`${session}/${terminal}`)?.dispose()
