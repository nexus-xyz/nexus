import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { type Prompt, useSessionRow } from '@/models/sessions'
import { askInRow } from '../inRow'
import { InRow } from './Card'
import { Permission } from './Permission'

/** A row that has just come still grows into view, in ms. */
const SETTLES = 1_000
/** Less of it in view than this, and the card over the composer asks instead. */
const [LEAST, ENOUGH] = [0.6, 0.98]
/** The transcript is at its end with this much left under the row, in px: its last line and its own end. */
const NEAR = 120

/**
 * A request in the row of its call: what it is, the whole of it, and the answers. It is the card of the composer in
 * another place (./Card.tsx). Scrolled out of view, the row is `plain` and that card comes back.
 */
export function RowAsk({ session, prompt, picture, plain }: { session: string; prompt: Prompt; picture: ReactNode; plain: ReactNode }) {
  const agent = useSessionRow(session)?.agent
  const box = useRef<HTMLDivElement>(null)
  const [here, setHere] = useState(true)
  useLayoutEffect(() => (here ? askInRow(prompt.requestId) : undefined), [here, prompt.requestId])
  useEffect(() => {
    const [row, view] = [box.current, box.current?.closest('[role=log]')]
    if (!row || !view) return
    const look = () => {
      const [one, all] = [row.getBoundingClientRect(), view.getBoundingClientRect()]
      if (!one.height || !all.height) return
      const part = (Math.min(one.bottom, all.bottom) - Math.max(one.top, all.top)) / Math.min(one.height, all.height)
      setHere((was) => part >= (was ? LEAST : ENOUGH))
    }
    // Only a row at the end grows into view. One that is above, or below what somebody reads, leaves it to the composer at once.
    const first = requestAnimationFrame(() => {
      const [one, all] = [row.getBoundingClientRect(), view.getBoundingClientRect()]
      const left = view.scrollHeight - view.scrollTop - view.clientHeight
      if (one.top < all.top || left > one.height + NEAR) look()
    })
    const watch = new ResizeObserver(look)
    const timer = setTimeout(() => {
      watch.observe(row)
      watch.observe(view)
      view.addEventListener('scroll', look, { passive: true })
    }, SETTLES)
    return () => {
      cancelAnimationFrame(first)
      clearTimeout(timer)
      watch.disconnect()
      view.removeEventListener('scroll', look)
    }
  }, [])
  const place = useMemo(() => ({ picture }), [picture])
  return (
    <div ref={box}>
      {here ? (
        <InRow.Provider value={place}>
          <Permission session={session} prompt={prompt} more={0} agent={agent} />
        </InRow.Provider>
      ) : (
        plain
      )}
    </div>
  )
}
