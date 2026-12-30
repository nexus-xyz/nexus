import { memo, type RefObject, Suspense, useEffect, useState } from 'react'
import { part } from '@/models/registry'
import { QUOTE_MAX, quoteBlock } from '@/lib/quote'

const CiteMenu = part(() => import('./CiteMenu').then((m) => m.CiteMenu))

export interface Picked {
  quote: string
  /** Where the passage is on the screen. */
  top: number
  bottom: number
  left: number
}

/** The selection, when it lies inside one finished answer of `within`. */
function pickedIn(within: HTMLElement | null): Picked | undefined {
  const selection = window.getSelection()
  if (!within || !selection || selection.isCollapsed || !selection.rangeCount) return undefined
  const answerOf = (node: Node | null) => (node instanceof Element ? node : node?.parentElement)?.closest('[data-answer]')
  const answer = answerOf(selection.anchorNode)
  const quote = selection.toString()
  if (!answer || !within.contains(answer) || answerOf(selection.focusNode) !== answer || !quoteBlock(quote) || quote.length > QUOTE_MAX) return undefined
  const box = selection.getRangeAt(0).getBoundingClientRect()
  return { quote, top: box.top, bottom: box.bottom, left: box.left + box.width / 2 }
}

/** What can be done with a selected passage of an answer: reply to it with the next message, or ask on the side. */
export const Cite = memo(function Cite({ session, within }: { session: string; within: RefObject<HTMLDivElement | null> }) {
  const [picked, setPicked] = useState<Picked>()
  const [replying, setReplying] = useState(false)

  useEffect(() => {
    // The box for a reply takes the selection away, and must stay.
    if (replying) return
    let pressed = false
    let later: ReturnType<typeof setTimeout> | undefined
    const read = () => !pressed && setPicked(pickedIn(within.current))
    const down = () => (pressed = true)
    const up = () => ((pressed = false), (later = setTimeout(read)))
    const hide = () => setPicked(undefined)
    const view = within.current
    document.addEventListener('selectionchange', read)
    view?.addEventListener('pointerdown', down)
    window.addEventListener('pointerup', up)
    view?.addEventListener('scroll', hide, { passive: true })
    return () => {
      clearTimeout(later)
      document.removeEventListener('selectionchange', read)
      view?.removeEventListener('pointerdown', down)
      window.removeEventListener('pointerup', up)
      view?.removeEventListener('scroll', hide)
    }
  }, [within, replying])

  if (!picked) return null
  return (
    <Suspense>
      <CiteMenu session={session} picked={picked} onReply={() => setReplying(true)} onClose={() => (setPicked(undefined), setReplying(false))} />
    </Suspense>
  )
})
