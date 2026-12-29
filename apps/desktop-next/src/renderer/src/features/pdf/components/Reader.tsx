import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from 'react'
import { createStore, useStore } from 'zustand'
import { Undo2 } from 'lucide-react'
import { keyCaps, keysLabel } from '@/models/keys'
import { failed, notify } from '@/models/notices'
import type { PdfQuote } from '@/models/pdf'
import { call, platform } from '@/services/platform'
import { Button, ContextMenu, ContextMenuItem, Dialog, EmptyState, Input, Skeleton, Splitter, Tabs, TabsContent, TabsList, TabsTrigger } from '@/ui'
import { HUES } from '@shared/pdfNotes'
import type { PdfHead } from '@/models/workbench/files'
import { restore, type Live } from '../process/visit'
import type { Visit } from '../process/protocol'
import { PdfSource } from '../source'
import { Book, type Frame, NO_BOOK } from '../book'
import { Notebook, type NotebookState } from '../notebook'
import { question } from '../read/ask'
import { citation, cited } from '../read/citation'
import { pageName } from '../read/labels'
import { zoomOfWheel } from '../read/textBlock'
import { placeIn, resumeSearch } from '../resume'
import { readingOf, SIDEBAR } from '../reading'
import { XfaFrame } from '../xfa/XfaFrame'
import '../pages.css'
import { Contents } from './Contents'
import { DrawBar } from './Draw'
import { FindBar } from './FindBar'
import { FirstPage } from './FirstPage'
import { Flags } from './Flags'
import { ImportBar } from './ImportBar'
import { useLinkPreview } from './LinkPreview'
import { Marks } from './Marks'
import { NotesTab } from './NotesTab'
import { Toolbar } from './Toolbar'
import { Unpinned } from './Unpinned'

// The reader (the design is today's app's: nexus #2973). The file's pages are untrusted: they are drawn,
// never run, and nothing in them is loaded from elsewhere or opened without a word from the person.

const NO_NOTES = createStore<Pick<NotebookState, 'tool' | 'selected' | 'notes'>>(() => ({ notes: [] }))
/** Narrower than this, the sidebar lies over the pages and closes after a jump. */
const FLOATS = 560
const NARROW = 400

export interface FrameSession {
  visit?: Visit
  password?: string
  onLive(live?: Live): void
  link(url: string): void
}

export interface ReaderProps {
  openOutside?(): void
  source: PdfHead
  /** The file's name, for a citation. */
  path: string
  /** What its place is kept under: its whole path on this computer, or the session's name for it. */
  file: string
  /** Its path for an agent. */
  forAgent: string
  /** Puts a question about a passage before an agent, unsent. */
  onAsk?(words: string): void
  /** Where an answer led to. */
  quote?: PdfQuote
}

export function Reader({ openOutside, source, path, file, forAgent, onAsk, quote, session }: ReaderProps & { session?: FrameSession }) {
  const { sha256 } = source
  const root = useRef<HTMLDivElement>(null)
  const host = useRef<HTMLDivElement>(null)
  const [notebook, setNotebook] = useState<Notebook>()
  const book = notebook?.book
  const [tab, setTab] = useState<'contents' | 'notes' | undefined>(session?.visit?.tab)
  const [unpinned, setUnpinned] = useState(false)
  const [height, setHeight] = useState(600)
  const [contents, setContents] = useState({ open: false, width: SIDEBAR.usual })
  const [width, setWidth] = useState(1000)
  const panel = useRef(contents)
  /** Counts the times that a file that could not be read on was opened again. */
  const [tries, setTries] = useState(0)
  const last = useRef<{ file: string; place: ReturnType<typeof placeIn> }>(undefined)

  // What was read last is there again: after a restart, and when the file changed on disk.
  useEffect(() => {
    let made: Book | undefined
    let notes: Notebook | undefined
    let unsubscribe: (() => void) | undefined
    let gone = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const keep = () => {
      clearTimeout(timer)
      timer = undefined
      notes?.write()
      if (!made?.state.pages) return
      const place = placeIn(made, panel.current, !!document.activeElement?.closest('[data-pdf-find]'))
      last.current = { file, place }
      void call('app.pdf.keepReading', { file, reading: place.reading }).catch(() => {})
    }
    void call('app.pdf.reading', { file })
      .catch(() => null)
      .then((kept) => {
        if (gone) return
        const place = last.current?.file === file ? last.current.place : undefined
        const reading = place?.reading ?? session?.visit?.reading ?? readingOf(kept)
        panel.current = reading.contents
        setContents(reading.contents)
        const bytes = new PdfSource(source)
        made = new Book(host.current!, bytes, reading, session?.password)
        unsubscribe = made.store.subscribe((now, was) => {
          if (now.spot !== was.spot || now.zoom !== was.zoom || now.layout !== was.layout || now.theme !== was.theme) timer ??= setTimeout(keep, 1000)
        })
        resumeSearch(made, place?.search)
        notes = new Notebook(made, bytes, file, !!session?.visit)
        if (session?.visit) restore(notes, session.visit)
        setNotebook(notes)
      })
    window.addEventListener('pagehide', keep)
    return () => {
      gone = true
      window.removeEventListener('pagehide', keep)
      keep()
      unsubscribe?.()
      notes?.close()
      made?.close()
      setNotebook(undefined)
    }
  }, [source, file, tries, session])
  const show = (next: typeof contents) => {
    panel.current = next
    setContents(next)
    if (book) void call('app.pdf.keepReading', { file, reading: { spot: book.state.spot, zoom: book.state.zoom, mode: book.state.layout, theme: book.state.theme, contents: next } }).catch(() => {})
  }

  useEffect(() => {
    const watch = new ResizeObserver(([entry]) => {
      setWidth(entry!.contentRect.width)
      setHeight(entry!.contentRect.height - 36)
    })
    watch.observe(root.current!)
    return () => watch.disconnect()
  }, [])

  // A pinch on a trackpad comes as a wheel with Control. Many come between two frames.
  const pointer = useRef<[number, number]>(undefined)
  useEffect(() => {
    const pages = host.current!
    let [by, frame] = [1, 0]
    const wheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return
      event.preventDefault()
      event.stopPropagation()
      by *= zoomOfWheel(event)
      frame ||= requestAnimationFrame(() => {
        book?.zoomBy(by, [event.clientX, event.clientY])
        ;[by, frame] = [1, 0]
      })
    }
    pages.addEventListener('wheel', wheel, { passive: false })
    return () => {
      pages.removeEventListener('wheel', wheel)
      cancelAnimationFrame(frame)
    }
  }, [book])
  /** To the text the pointer was on last, or in the middle of the view. */
  const zoomToText = () => {
    const box = host.current!.getBoundingClientRect()
    void book?.zoomToText(...(pointer.current ?? [box.left + box.width / 2, box.top + box.height / 2]))
  }

  const state = useStore(book?.store ?? NO_BOOK)
  const form = state.xfaDrawn
  const { pages, page, labels, info, outline, selection, finding, trail, theme, frames } = state
  const { tool, selected } = useStore(notebook?.store ?? NO_NOTES)
  const preview = useLinkPreview(book)
  const [link, setLink] = useState<string>()
  useEffect(() => {
    if (!session || !notebook) return
    session.onLive({ notebook, contents, tab, overlay: !!(unpinned || preview.shown || link) })
    return () => session.onLive()
  }, [session, notebook, contents, tab, unpinned, preview.shown, link])
  const showLink = session?.link ?? setLink
  const floats = width < FLOATS
  const shown = outline.length ? (tab ?? 'contents') : 'notes'
  const open = contents.open && (outline.length > 0 || tab === 'notes')
  const back = trail.back.at(-1)
  const focus = () => host.current?.focus({ preventScroll: true })
  const toggle = (which = shown) => {
    setTab(which)
    show({ ...contents, open: !(open && which === shown) })
  }
  const closeFind = () => (book?.closeFind(), focus())

  const copy = (withPage: boolean, event?: ClipboardEvent) => {
    if (!book || !selection) return
    const [from, to] = Book.ends(selection)
    const whole = (text: string) => (withPage ? cited(text, citation(info, path, labels, from.page + 1, to.page + 1)) : text)
    const words = book.words(selection)
    if (typeof words === 'string' && event) event.clipboardData?.setData('text/plain', whole(words))
    else void Promise.resolve(words).then((text) => navigator.clipboard.writeText(whole(text))).then(() => withPage && notify('Copied with citation'), failed("Couldn't copy"))
    event?.preventDefault()
  }
  const ask = () => {
    if (!book || !selection || !onAsk) return
    const [from, to] = Book.ends(selection)
    const pages = [from.page + 1, to.page + 1] as const
    void Promise.resolve(book.words(selection)).then((words) => {
      const asked = question(words, { info, path, labels, pages, forAgent })
      if (asked) onAsk(asked)
    }, failed("Couldn't read the page"))
  }
  useEffect(() => {
    if (book && quote) void book.showQuote(quote.page, quote.words, quote.sure)
  }, [book, quote])
  // Ahead of the text layer, which copies in the order of its own spans.
  const copying = useRef(copy)
  useEffect(() => void (copying.current = copy))
  useEffect(() => {
    const heard = (event: ClipboardEvent) => {
      if (!host.current?.contains(document.activeElement) || document.activeElement?.matches('input, textarea')) return
      event.stopImmediatePropagation()
      copying.current(false, event)
    }
    document.addEventListener('copy', heard, true)
    return () => document.removeEventListener('copy', heard, true)
  }, [])

  /** Plain keys on the pages, for the selection or the note that was pressed. */
  const noteKeys = (key: string): boolean => {
    const { selection: chosen } = book!.state
    const hue = HUES[Number(key) - 1]
    if (key === 'p') notebook!.take('pen')
    else if (key === 'e') notebook!.take('eraser')
    else if (key === 'n') chosen ? void notebook!.mark(chosen, { card: true }) : notebook!.take('note')
    else if (key === 'h' && chosen) void notebook!.mark(chosen)
    else if (hue && chosen) void notebook!.mark(chosen, { hue })
    else if (hue && selected) notebook!.recolour(selected, hue)
    else if (key === 'l' && selected) notebook!.lift(selected)
    else if (key === 'enter' && selected) notebook!.edit(selected)
    else if ((key === 'backspace' || key === 'delete') && selected) notebook!.remove(selected)
    else if (key === 'z') zoomToText()
    else if (key === ']' || key === '[') notebook!.go(key === ']' ? 1 : -1)
    else return false
    return true
  }
  // While Alt is held, what is under the notes can be read.
  useEffect(() => {
    const peek = (event: Event) => root.current?.toggleAttribute('data-peek', event.type === 'keydown' && (event as unknown as KeyboardEvent).key === 'Alt')
    const all = ['keydown', 'keyup', 'blur'] as const
    for (const kind of all) window.addEventListener(kind, peek)
    return () => all.forEach((kind) => window.removeEventListener(kind, peek))
  }, [])

  const keys = (event: KeyboardEvent) => {
    if (form || !book?.state.pages || !notebook) return
    const mod = platform().os === 'mac' ? event.metaKey : event.ctrlKey
    const key = event.key.toLowerCase()
    const typing = (event.target as Element).matches('input, textarea')
    const inPages = event.target === host.current
    if (inPages && !mod && event.key.length === 1 && notebook.typeEarly(event.key)) void 0
    else if (mod && event.altKey && event.code === 'Digit3' && outline.length) toggle('contents')
    else if (mod && event.altKey && event.code === 'Digit4') toggle('notes')
    else if (mod && key === 'z' && !typing && notebook.step(event.shiftKey ? 'redo' : 'undo')) void 0
    else if (inPages && !mod && !event.altKey && !event.shiftKey && noteKeys(key)) void 0
    else if (mod && !event.altKey && !event.shiftKey && key === 'f') {
      book.openFind()
      root.current?.querySelector<HTMLInputElement>('[data-pdf-find] input')?.select()
    } else if (mod && key === 'g' && finding) book.step(event.shiftKey ? -1 : 1)
    else if (mod && (key === '+' || key === '=')) book.zoomBy(1.2)
    else if (mod && key === '-') book.zoomBy(1 / 1.2)
    else if (mod && key === '0') book.zoomTo({ scale: 1 / 0.75 })
    else if (((mod && key === '[') || (event.altKey && !mod && key === 'arrowleft')) && !typing && book.travel('back')) void 0
    else if (((mod && key === ']') || (event.altKey && !mod && key === 'arrowright')) && !typing && book.travel('forward')) void 0
    else if (mod && event.shiftKey && key === 'c' && selection && !typing) copy(true)
    else if (mod && event.altKey && event.code === 'KeyA' && selection && onAsk && !typing) ask()
    else if (mod && !event.altKey && key === 'a' && inPages) book.selectAll()
    else if (inPages && !mod && !event.altKey && !event.shiftKey && (key === 'arrowleft' || key === 'arrowright') && host.current!.scrollWidth <= host.current!.clientWidth + 1) book.turn(key === 'arrowleft' ? -1 : 1)
    else if (key === 'escape' && preview.shown) preview.close()
    else if (key === 'escape' && tool) notebook.take()
    else if (key === 'escape' && selected) notebook.select()
    else if (key === 'escape' && finding) closeFind()
    else if (key === 'escape' && open && floats) {
      toggle()
      focus()
    } else if (key === 'escape' && selection) book.clearSelection()
    else {
      // The arrows with Shift grow the selection.
      if (inPages && event.shiftKey) book.select(true)
      return
    }
    event.preventDefault()
    event.stopPropagation()
  }

  /** The point of a page that was pressed, in points. */
  const pointAt = (event: { clientX: number; clientY: number }): { frame: Frame; x: number; y: number } | undefined => {
    const box = host.current!.getBoundingClientRect()
    const [x, y] = [event.clientX - box.left + host.current!.scrollLeft, event.clientY - box.top + host.current!.scrollTop]
    const frame = frames.find((one) => x >= one.left && x <= one.left + one.width && y >= one.top && y <= one.top + one.height)
    return frame && { frame, x: (x - frame.left) / frame.scale, y: (y - frame.top) / frame.scale }
  }
  /** A stroke or a rub, until the button is up. Escape takes it back. */
  const draw = (event: PointerEvent) => {
    const start = pointAt(event)
    const hand = start && notebook?.press(start.frame.page, [start.x, start.y], start.frame.scale)
    if (!hand) return
    const off = new AbortController()
    const { frame } = start
    const box = host.current!.getBoundingClientRect()
    const on = (at: { clientX: number; clientY: number }): [number, number] => [(at.clientX - box.left + host.current!.scrollLeft - frame.left) / frame.scale, (at.clientY - box.top + host.current!.scrollTop - frame.top) / frame.scale]
    const heard = { signal: off.signal, capture: true }
    window.addEventListener('pointermove', (move) => (move.getCoalescedEvents?.() ?? [move]).forEach((one) => hand.to(on(one), one.timeStamp / 1000)), heard)
    window.addEventListener('pointerup', (up) => (off.abort(), hand.end(on(up))), heard)
    window.addEventListener('pointercancel', () => (off.abort(), hand.cancel()), heard)
    window.addEventListener('keydown', (key) => key.key === 'Escape' && (key.stopPropagation(), off.abort(), hand.cancel()), heard)
  }
  const press = (event: PointerEvent) => {
    preview.close()
    // The mouse's own buttons for back and forward.
    if (event.button === 3 || event.button === 4) {
      if (book?.travel(event.button === 3 ? 'back' : 'forward')) event.preventDefault()
      return
    }
    if (event.button !== 0 || !book || !notebook || !(event.target as Element).closest('.pdfViewer')) return
    notebook.select()
    if (tool === 'note') {
      event.preventDefault()
      const at = pointAt(event)
      if (at) notebook.stick(at.frame.page, [at.x, at.y])
      return
    }
    if (tool) {
      event.preventDefault()
      draw(event)
      return
    }
    if (!event.shiftKey) book.clearSelection()
    book.select(true)
    // The last change is told after the button is up.
    window.addEventListener('pointerup', () => setTimeout(() => book.select(false)), { once: true })
  }
  // A link of the file never moves the app: a web address is asked about first.
  const follow = (event: React.MouseEvent) => {
    const target = event.target as Element
    const href = target.closest('a')?.getAttribute('href')
    if (!href && notebook && target.closest('.pdfViewer') && !book?.state.selection) {
      const at = pointAt(event)
      const id = at && notebook.passageAt(at.frame.page, at.x, at.y)
      if (id) notebook.select(id)
    }
    if (!href || href.startsWith('#')) return
    event.preventDefault()
    if (/^https?:\/\//.test(href)) showLink(href)
  }

  // The row that was pressed is gone with the sidebar: the pages take the keyboard.
  const leave = () => {
    if (!floats) return
    show({ ...contents, open: false })
    focus()
  }
  const list = open && notebook && book && (
    <div className={floats ? 'absolute inset-y-0 left-0 z-30 flex max-w-full bg-menu floats shadow-pop ring-1 ring-ring-menu' : 'flex shrink-0 border-r border-border'} style={{ width: contents.width }}>
      <div className="min-w-0 flex-1">
        <Tabs panels value={shown} onValueChange={(next) => setTab(next as typeof shown)} className="flex h-full flex-col">
          {outline.length > 0 && (
            <TabsList bar className="mx-2 mt-2 shrink-0">
              <TabsTrigger value="contents" className="px-2">
                Table of contents
              </TabsTrigger>
              <TabsTrigger value="notes" className="px-2">
                Notes
              </TabsTrigger>
            </TabsList>
          )}
          <TabsContent value="contents" tabIndex={-1} className="min-h-0 flex-1 outline-none">
            <Contents book={book} onGo={leave} />
          </TabsContent>
          <TabsContent value="notes" tabIndex={-1} className="min-h-0 flex-1 outline-none">
            <NotesTab notebook={notebook} path={path} onGo={leave} onNew={() => (notebook.loose(), setUnpinned(true))} />
          </TabsContent>
        </Tabs>
      </div>
      <Splitter value={contents.width} min={SIDEBAR.least} max={SIDEBAR.most} onChange={(next) => show({ ...contents, width: next })} onReset={() => show({ ...contents, width: SIDEBAR.usual })} className="-ml-1.5 shrink-0" />
    </div>
  )

  return (
    <div ref={root} data-pdf data-paper={theme} className="flex h-full min-h-0 flex-col" onKeyDown={keys} onKeyUp={(event) => event.key === 'Shift' && book?.state.choosing && setTimeout(() => book.select(false))}>
      {!form && (notebook && pages > 0 ? <Toolbar notebook={notebook} narrow={width < NARROW} sidebar={open} onSidebar={() => toggle()} /> : <div className="h-9 shrink-0 border-b border-border" />)}
      {state.failure === 'xfa' && <div role="status" className="shrink-0 border-b border-border px-3 py-2 text-sm">{form ? "This form is shown as it is filled in here. Notes and highlights don't work on it." : 'This is a form made for Adobe Reader. Its pages may be empty here.'}</div>}
      {state.failure === 'unavailable' && pages > 0 && (
        <div role="status" className="flex shrink-0 items-center gap-3 border-b border-border px-3 py-2 text-sm">
          The rest of this file couldn't be read.
          <Button size="sm" onClick={() => setTries(tries + 1)}>
            Try again
          </Button>
        </div>
      )}
      <div className="relative flex min-h-0 flex-1">
        {!form && list}
        <div className="relative min-w-0 flex-1 overflow-hidden bg-well">
          {!form && book && finding && <FindBar book={book} onClose={closeFind} />}
          {state.failed && !pages && book ? <OpenError book={book} openOutside={openOutside} onAgain={() => setTries(tries + 1)} /> : !frames.length && <Skeleton className="m-4 h-64" />}
          <ContextMenu
            content={
              <>
                <ContextMenuItem disabled={!selection} keys={keyCaps('Mod+C')} onSelect={() => copy(false)}>
                  Copy
                </ContextMenuItem>
                <ContextMenuItem disabled={!selection} keys={keyCaps('Mod+Shift+C')} onSelect={() => copy(true)}>
                  Copy with citation
                </ContextMenuItem>
                {onAsk && (
                  <ContextMenuItem disabled={!selection} keys={keyCaps('Mod+Alt+A')} movesFocus onSelect={ask}>
                    Ask the agent
                  </ContextMenuItem>
                )}
                <ContextMenuItem disabled={!selection} keys={keyCaps('H')} onSelect={() => selection && void notebook?.mark(selection)}>
                  Highlight
                </ContextMenuItem>
                <ContextMenuItem keys={keyCaps('N')} movesFocus onSelect={() => (selection ? void notebook?.mark(selection, { card: true }) : notebook?.take('note'))}>
                  Add note
                </ContextMenuItem>
                <ContextMenuItem keys={keyCaps('Mod+A')} onSelect={() => book?.selectAll()}>
                  Select all
                </ContextMenuItem>
                <ContextMenuItem keys={keyCaps('Z')} onSelect={zoomToText}>
                  Zoom to text
                </ContextMenuItem>
              </>
            }
          >
            <div
              ref={host}
              role="document"
              aria-label={pages ? `PDF, page ${pageName(labels, page)}${pageName(labels, page) === String(page) ? '' : `, ${page}`} of ${pages}` : 'PDF'}
              tabIndex={0}
              data-tool={tool}
              onClickCapture={follow}
              onPointerDownCapture={press}
              onPointerOver={preview.onPointerOver}
              onPointerMove={(event) => (pointer.current = [event.clientX, event.clientY])}
              onPointerLeave={preview.onPointerLeave}
              onScroll={preview.shown && preview.close}
              className="selectable absolute inset-0 overflow-auto outline-none focus-visible:ring-1 focus-visible:ring-focus focus-visible:ring-inset"
              hidden={form || (state.failed && !pages)}
            >
              {!form && notebook && <Marks notebook={notebook} onCopy={() => copy(true)} onAsk={onAsk && ask} />}
            </div>
          </ContextMenu>
          {book && <XfaFrame book={book} onLink={showLink} />}
          {!session && sha256 && !quote && !state.failed && <FirstPage key={sha256} path={path} sha256={sha256} file={file} host={host} />}
          {!form && notebook && pages > 0 && <Flags notebook={notebook} height={height} />}
          {!form && notebook && <Unpinned notebook={notebook} open={unpinned} onOpenChange={setUnpinned} />}
          {!form && notebook && <DrawBar notebook={notebook} />}
          {!form && notebook && <ImportBar notebook={notebook} />}
          {!form && preview.card}
          {!form && book && back && (
            <Button size="sm" icon={Undo2} title={keysLabel('Mod+[')} className="absolute bottom-3 left-3 z-10 animate-arrive bg-menu shadow-pop" onClick={() => (book.travel('back'), focus())}>
              Back to page {pageName(labels, back.page)}
            </Button>
          )}
        </div>
      </div>
      {link && (
        <Dialog
          open
          onOpenChange={() => setLink(undefined)}
          title="Open this link?"
          description={link}
          footer={
            <>
              <Button onClick={() => setLink(undefined)}>Cancel</Button>
              <Button variant="primary" onClick={() => (setLink(undefined), void call('app.openExternal', { url: link }))}>
                Open link
              </Button>
            </>
          }
        />
      )}
    </div>
  )
}

function OpenError({ book, openOutside, onAgain }: { book: Book; openOutside?: () => void; onAgain(): void }) {
  const input = useRef<HTMLInputElement>(null)
  const { failure } = book.state
  if (failure === 'password' || failure === 'wrong-password') {
    const unlock = () => {
      const field = input.current!
      if (!field.value) return field.focus()
      book.unlock(field.value)
      field.value = ''
    }
    return (
      <EmptyState
        className="h-full"
        title={failure === 'password' ? 'This PDF is password protected' : "That password didn't work"}
        action={
          // Not a form: the frame that the reader may be in is not allowed to send one.
          <div className="flex items-center gap-2">
            <Input ref={input} type="password" aria-label="Password" placeholder="Password" autoComplete="off" autoFocus onKeyDown={(event) => event.key === 'Enter' && !event.nativeEvent.isComposing && unlock()} />
            <Button onClick={unlock}>Open</Button>
          </div>
        }
      />
    )
  }
  const invalid = failure === 'damaged' || failure === 'not-pdf'
  return (
    <EmptyState
      className="h-full"
      title={invalid ? "This file isn't a PDF that can be opened" : failure === 'unavailable' ? "This file isn't available" : "Couldn't open this PDF"}
      description={openOutside ? undefined : 'Open the file on the computer that has it.'}
      action={failure === 'unavailable' ? <Button onClick={onAgain}>Try again</Button> : openOutside && <Button onClick={openOutside}>Open in default app</Button>}
    />
  )
}
