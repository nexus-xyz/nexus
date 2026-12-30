import { createRoot } from 'react-dom/client'
import { useNotices } from '@/models/notices'
import { call } from '@/services/platform'
import { TooltipProvider } from '@/ui'
import '@/ui/styles.css'
import { Reader, type FrameSession } from '../components/Reader'
import { capture, replay } from './input'
import { connect } from './platform'
import { fromPane, type Drafts, type Look, type Open, type ToPane } from './protocol'
import { canRest, remember, type Live } from './visit'

function apply(look: Look) {
  const html = document.documentElement
  if (look.theme) html.dataset.theme = look.theme
  else delete html.dataset.theme
  html.toggleAttribute('data-reduce-motion', look.reduce)
  html.style.fontSize = look.size
  html.style.backgroundColor = look.ground
}

export function start(port: MessagePort, open: Open) {
  const send = (message: ToPane | Drafts) => port.postMessage(message)
  const bridge = connect(open.os, send)
  const source = { ...open.source, block: bridge.block }
  let currentLive: Live | undefined
  const session: FrameSession = { onLive: live => { currentLive = live }, visit: open.visit, password: open.password, link: url => send({ kind: 'link', url }) }
  // Only a reader that is no longer drawn starts again. pdf.js rejects each draw that it gives up, and goes on.
  const root = createRoot(document.getElementById('root')!, { onUncaughtError: () => send({ kind: 'failed' }) })
  const ask = (words: string) => send({ kind: 'ask', words })
  const outside = () => send({ kind: 'openOutside' })
  const render = (quote = open.quote) => root.render(
    <TooltipProvider>
      <Reader source={source} file="" path={open.path} forAgent={open.forAgent} quote={quote}
        onAsk={open.ask ? ask : undefined} openOutside={open.outside ? outside : undefined} session={session} />
    </TooltipProvider>,
  )
  const stumbled = () => send({ kind: 'stumbled' })
  window.addEventListener('error', event => { if (event.error) stumbled() })
  window.addEventListener('unhandledrejection', stumbled)
  useNotices.subscribe(items => {
    const last = items.at(-1)
    if (last) send({ kind: 'notice', title: last.title, tone: last.tone })
  })
  apply(open.look)
  render()

  let version = 0
  const down = new Set<number>()
  /** In a field with words, or with words selected. The page number keeps the keyboard after a jump: it is neither. */
  function atWords() {
    const field = document.activeElement?.matches('input,textarea,[contenteditable=true]') && document.activeElement
    return field ? !field.matches('[aria-label="Page"]') : !!document.getSelection()?.toString()
  }
  function idle() {
    const live = currentLive
    return !!live && canRest(live.notebook.book.state, live.notebook.state, live.notebook.book.recognizing || live.overlay || down.size > 0 || bridge.busy() ||
      !!document.querySelector('[role="menu"], [role="dialog"], [role="listbox"], [data-state="open"][aria-expanded="true"]') ||
      atWords())
  }
  let sent = false
  const activity = () => {
    version++
    if (sent) return
    sent = true
    requestAnimationFrame(() => { sent = false })
    send({ kind: 'state', idle: false, active: true })
  }
  window.addEventListener('pointerdown', e => down.add(e.pointerId), true)
  for (const name of ['pointerup', 'pointercancel'] as const) window.addEventListener(name, e => down.delete(e.pointerId), true)
  for (const name of ['pointerdown', 'pointerup', 'pointermove', 'wheel', 'keydown', 'scroll', 'input', 'selectionchange']) {
    window.addEventListener(name, activity, { capture: true, passive: true })
  }
  window.addEventListener('keydown', e => {
    if (!e.defaultPrevented && (e.metaKey || e.ctrlKey || e.altKey || e.key === 'F6' || e.key === 'Escape')) {
      send({ kind: 'key', event: capture(e) })
    }
  })
  let approved = -1
  async function rest() {
    const live = currentLive
    const current = version
    if (live && idle()) {
      const { notebook } = live
      const { book } = notebook
      const visit = remember(live)
      try {
        await Promise.all([notebook.write(), call('app.pdf.keepReading', { file: '', reading: visit.reading })])
        if (version === current && currentLive === live && idle()) {
          approved = version
          send({ kind: 'picture', visit, label: book.host.getAttribute('aria-label') ?? 'PDF', password: book.passwordForVisit() })
          return
        }
      } catch { /* A failed save leaves the live reader in place. */ }
    }
    send({ kind: 'state', idle: false, active: false })
  }

  let following = !!open.quote
  function drawn() {
    const live = currentLive
    const book = live?.notebook.book
    if (book?.state.failed) return send({ kind: 'drawn' })
    if (book && (!open.visit || live?.notebook.state.ready)) {
      const host = book.host
      const rect = host.getBoundingClientRect()
      if (open.visit && !following) {
        const visible = book.state.frames
        if (!visible.some(frame => frame.page === open.visit!.reading.spot.page)) return void requestAnimationFrame(drawn)
        host.scrollLeft = open.visit.left
        if (host.clientWidth === open.visit.width) host.scrollTop = open.visit.top
        if (visible.some(frame => !host.querySelector(`.page[data-page-number="${frame.page}"] canvas[data-themed]`))) {
          return void requestAnimationFrame(drawn)
        }
      }
      for (const page of host.querySelectorAll('.page canvas[data-themed]')) {
        const box = page.getBoundingClientRect()
        if (box.bottom > rect.top && box.top < rect.bottom && box.right > rect.left && box.left < rect.right) {
          send({ kind: 'drawn' })
          return
        }
      }
    }
    requestAnimationFrame(drawn)
  }
  requestAnimationFrame(drawn)
  port.onmessage = ({ data }) => {
    if (!fromPane(data)) return
    switch (data.kind) {
      case 'answer': return bridge.answer(data)
      case 'ping': return send({ kind: 'pong' })
      case 'theme':
        activity()
        return apply(data.look)
      case 'quote':
        following = true
        activity()
        return render(data.quote)
      case 'confirm': return send({ kind: 'state', active: false, idle: approved === version && idle() })
      case 'rest': return void rest()
      case 'left':
        // What a pointer that leaves ends: a tooltip and the preview of a link close, and the reader can rest.
        return void [...document.querySelectorAll(':hover')].at(-1)?.dispatchEvent(new PointerEvent('pointerout', { bubbles: true }))
      case 'end': {
        const early = currentLive?.notebook.release()
        if (early?.notes.length) send({ kind: 'drafts', ...early })
        root.unmount()
        return port.close()
      }
      case 'input': {
        const pages = currentLive?.notebook.book.host
        if (!pages) return
        if (data.focus) pages.focus({ preventScroll: true })
        replay(pages, data.events)
      }
    }
  }
  return () => currentLive
}
