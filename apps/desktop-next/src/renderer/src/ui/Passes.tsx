import { type PointerEvent, type ReactNode, useEffect, useRef } from 'react'
import { LogoMark } from './Logo'
import { cn } from '@/lib/cn'

/**
 * What an invitation gives, as a thing: a pass for each of two people, or one alone that was received. Sized by the
 * text size it stands in. The light on it follows the pointer over `passLight`'s box. The words beside it say the same.
 */
export function Passes({ theirs, plan, className }: { /** Who has the other one. Without it there is one pass. */ theirs?: string; /** Without it a pass has only the mark: it is too small to read. */ plan?: string; className?: string }) {
  return (
    <div aria-hidden className={cn('passes', className)}>
      {theirs && <Pass who={theirs} plan={plan} at="back" />}
      <Pass who="You" plan={plan} at="front" />
    </div>
  )
}

const Pass = ({ who, plan, at }: { who: string; plan?: string; at: 'back' | 'front' }) => (
  <div className="pass" data-pass={at}>
    {plan && <span className="absolute inset-x-[1.25em] top-[1.1em] truncate leading-[1.4]">{who}</span>}
    <span className="pass-mark">
      <LogoMark />
      <LogoMark />
      <LogoMark />
    </span>
    {plan && (
      <span className="absolute inset-x-[1.25em] bottom-[1.05em] flex flex-col leading-[1.3]">
        <b className="text-[1.6em] leading-[1.15] font-semibold tracking-[-0.025em] [word-spacing:0.12em]">1 month</b>of {plan}
      </span>
    )}
  </div>
)

/** For the box around `Passes`: it writes where the pointer is, eased, and only while something still moves. */
export function usePassLight() {
  const box = useRef<HTMLDivElement>(null)
  const light = useRef({ to: [0, 0], at: [0, 0], frame: 0 })
  useEffect(() => {
    const now = light.current
    return () => cancelAnimationFrame(now.frame)
  }, [])
  const step = () => {
    const now = light.current
    now.at = now.at.map((v, i) => v + (now.to[i]! - v) * 0.09)
    const rests = Math.abs(now.to[0]! - now.at[0]!) + Math.abs(now.to[1]! - now.at[1]!) < 0.002
    if (rests) now.at = [...now.to]
    box.current?.style.setProperty('--px', now.at[0]!.toFixed(4))
    box.current?.style.setProperty('--py', now.at[1]!.toFixed(4))
    now.frame = rests ? 0 : requestAnimationFrame(step)
  }
  const aim = (x: number, y: number) => {
    light.current.to = [x, y]
    light.current.frame ||= requestAnimationFrame(step)
  }
  return {
    ref: box,
    onPointerMove: (e: PointerEvent) => {
      if (e.pointerType !== 'mouse' || document.documentElement.hasAttribute('data-reduce-motion') || matchMedia('(prefers-reduced-motion: reduce)').matches) return
      const at = e.currentTarget.getBoundingClientRect()
      aim(((e.clientX - at.left) / at.width) * 2 - 1, ((e.clientY - at.top) / at.height) * 2 - 1)
    },
    onPointerLeave: () => aim(0, 0),
  }
}

/** An offer: the passes, and beside them, or under them where it is narrow, what it is and its one button. */
export function PassTile({ label, title, theirs, plan, children }: { label: string; title: string; theirs?: string; plan: string; children: ReactNode }) {
  return (
    <div className="@container">
      <section aria-label={label} {...usePassLight()} className="flex flex-col items-center gap-x-6 gap-y-3 overflow-hidden rounded-lg bg-well p-6 @min-[600px]:flex-row-reverse @min-[600px]:py-4">
        <Passes theirs={theirs} plan={plan} className="text-[8px] @min-[600px]:text-[9.5px]" />
        <div className="flex w-full min-w-0 flex-1 flex-col items-start">
          <h3 className="text-xl font-semibold tracking-[-0.02em] text-balance text-foreground">{title}</h3>
          {children}
        </div>
      </section>
    </div>
  )
}
