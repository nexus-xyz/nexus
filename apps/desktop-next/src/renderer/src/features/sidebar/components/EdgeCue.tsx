import { memo, useEffect, useRef, useState } from 'react'
import { ChevronDown, ChevronUp } from 'lucide-react'
import { Icon } from '@/ui'

/** A pill at the edge of the list that says how many sessions out of sight wait on the person, and goes to the nearest. */
export const EdgeCue = memo(function EdgeCue({ side }: { side: 'top' | 'bottom' }) {
  const anchor = useRef<HTMLDivElement>(null)
  const [count, setCount] = useState(0)
  const away = () => {
    const list = anchor.current?.closest<HTMLElement>('.scroll-y')
    if (!list) return []
    const box = list.getBoundingClientRect()
    return [...list.querySelectorAll<HTMLElement>('[data-needs]')].filter((row) => {
      const { top, bottom } = row.getBoundingClientRect()
      return side === 'top' ? bottom <= box.top + 4 : top >= box.bottom - 4
    })
  }
  useEffect(() => {
    const list = anchor.current?.closest<HTMLElement>('.scroll-y')
    if (!list) return
    let frame = 0
    const see = () => {
      frame = 0
      setCount(away().length)
    }
    // Once a frame, whatever moved: it reads where every such row is.
    const look = () => void (frame ||= requestAnimationFrame(see))
    look()
    list.addEventListener('scroll', look, { passive: true })
    const rows = new MutationObserver(look)
    rows.observe(list, { childList: true, subtree: true, attributeFilter: ['data-needs'] })
    const size = new ResizeObserver(look)
    size.observe(list)
    return () => {
      cancelAnimationFrame(frame)
      list.removeEventListener('scroll', look)
      rows.disconnect()
      size.disconnect()
    }
    // `away` reads the page each time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [side])
  return (
    <div ref={anchor} className={side === 'top' ? 'sticky top-0 z-10 h-0' : 'sticky bottom-0 z-10 h-0'}>
      {count > 0 && (
        <button
          type="button"
          onClick={() => (side === 'top' ? away().at(-1) : away()[0])?.scrollIntoView({ block: 'center' })}
          className={`press absolute left-1/2 animate-pop flex h-6 -translate-x-1/2 items-center gap-1 rounded-full bg-lid px-2 text-xs font-medium whitespace-nowrap text-waiting shadow-panel ${side === 'top' ? 'top-1.5' : 'bottom-1.5'}`}
        >
          <Icon icon={side === 'top' ? ChevronUp : ChevronDown} size={12} />
          {count === 1 ? 'Needs input' : `${count} need input`}
        </button>
      )}
    </div>
  )
})
