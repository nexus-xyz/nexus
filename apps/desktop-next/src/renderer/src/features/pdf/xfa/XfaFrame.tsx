import { useLayoutEffect, useRef } from 'react'
import type { Book } from '../book'
import { connect } from './messages'

export function XfaFrame({ book, onLink }: { book: Book; onLink(url: string): void }) {
  const frame = useRef<HTMLIFrameElement>(null)
  const active = book.state.failure === 'xfa' && location.protocol === 'app:' && book.state.xfaDrawn !== false
  useLayoutEffect(() => {
    const child = frame.current?.contentWindow
    if (child) return connect(child, (port) => book.sendForm(port), (drawn) => book.formResult(drawn), onLink)
  }, [active, book, onLink])
  return active ? (
    <iframe ref={frame} title="PDF form" sandbox="allow-scripts" referrerPolicy="no-referrer" src="app://xfa/pdf-xfa.html"
      className="absolute inset-0 z-20 h-full w-full border-0 bg-card" hidden={!book.state.xfaDrawn} />
  ) : null
}
